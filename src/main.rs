use std::time::Duration;

use alloy::providers::{Provider, ProviderBuilder};
use eyre::{bail, Context, Result};
use sea_orm::Database;
use tokio::{signal, time::sleep};

mod config;
mod database;
mod entities;
mod scanner;

use config::{CHAIN_ID, CONFIRMATIONS, DATABASE_URL, POLL_INTERVAL_SECS, RPC_URL};
use database::{create_tables, ensure_database};
use scanner::{next_block_to_scan, safe_tip, scan_block, upsert_chain};

#[tokio::main]
async fn main() -> Result<()> {
    ensure_database(DATABASE_URL)
        .await
        .wrap_err("failed to ensure database exists")?;
    let db = Database::connect(DATABASE_URL)
        .await
        .wrap_err("failed to connect database")?;
    create_tables(&db)
        .await
        .wrap_err("failed to create tables")?;

    let provider = ProviderBuilder::new()
        .connect(RPC_URL)
        .await
        .wrap_err("failed to connect rpc provider")?;

    let rpc_chain_id = provider
        .get_chain_id()
        .await
        .wrap_err("failed to get chain id")?;
    let rpc_chain_id = i64::try_from(rpc_chain_id).wrap_err("chain id does not fit into i64")?;
    if rpc_chain_id != CHAIN_ID {
        bail!("rpc chain id mismatch: expected {CHAIN_ID}, got {rpc_chain_id}");
    }

    let latest = provider.get_block_number().await?;
    let confirmed = safe_tip(latest, CONFIRMATIONS);
    upsert_chain(&db, latest, confirmed, None).await?;

    let mut next_block = next_block_to_scan(&db, confirmed).await?;
    eprintln!(
        "service started: chain_id={CHAIN_ID}, rpc={RPC_URL}, database={DATABASE_URL}, next_block={next_block}"
    );

    loop {
        let latest = provider.get_block_number().await?;
        let stop_at = safe_tip(latest, CONFIRMATIONS);
        upsert_chain(&db, latest, stop_at, None).await?;

        while next_block <= stop_at {
            scan_block(&provider, &db, next_block).await?;
            upsert_chain(&db, latest, stop_at, Some(next_block)).await?;
            next_block += 1;
        }

        tokio::select! {
            _ = signal::ctrl_c() => {
                eprintln!("received ctrl-c, scanner stopped at next block {next_block}");
                break;
            }
            _ = sleep(Duration::from_secs(POLL_INTERVAL_SECS)) => {}
        }
    }

    Ok(())
}
