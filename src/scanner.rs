use alloy::{
    consensus::Transaction as _,
    network::TransactionResponse as _,
    primitives::{Address, TxKind, B256},
    providers::Provider,
    rpc::types::BlockNumberOrTag,
};
use eyre::{ContextCompat, Result};
use sea_orm::{
    sea_query::OnConflict, ActiveValue::Set, ColumnTrait, DatabaseConnection, EntityTrait,
    QueryFilter, QueryOrder,
};

use crate::{
    config::{CHAIN_ID, CHAIN_NAME, RPC_URL},
    entities,
};

pub async fn upsert_chain(
    db: &DatabaseConnection,
    latest_block: u64,
    confirmed_block: u64,
    last_scanned_block: Option<u64>,
) -> Result<()> {
    let chain = entities::chain::ActiveModel {
        chain_id: Set(CHAIN_ID),
        name: Set(CHAIN_NAME.to_owned()),
        rpc_url: Set(RPC_URL.to_owned()),
        latest_block: Set(i64::try_from(latest_block)?),
        confirmed_block: Set(i64::try_from(confirmed_block)?),
        last_scanned_block: Set(last_scanned_block.map(i64::try_from).transpose()?),
    };

    let mut update_columns = vec![
        entities::chain::Column::Name,
        entities::chain::Column::RpcUrl,
        entities::chain::Column::LatestBlock,
        entities::chain::Column::ConfirmedBlock,
    ];
    if last_scanned_block.is_some() {
        update_columns.push(entities::chain::Column::LastScannedBlock);
    }

    entities::chain::Entity::insert(chain)
        .on_conflict(
            OnConflict::column(entities::chain::Column::ChainId)
                .update_columns(update_columns)
                .to_owned(),
        )
        .exec(db)
        .await?;

    Ok(())
}

pub async fn next_block_to_scan(db: &DatabaseConnection, confirmed_block: u64) -> Result<u64> {
    let latest_stored = entities::block::Entity::find()
        .filter(entities::block::Column::ChainId.eq(CHAIN_ID))
        .order_by_desc(entities::block::Column::Number)
        .one(db)
        .await?;

    let next = latest_stored
        .map(|block| u64::try_from(block.number).map(|number| number + 1))
        .transpose()?
        .unwrap_or(confirmed_block);

    Ok(next)
}

pub fn safe_tip(latest: u64, confirmations: u64) -> u64 {
    latest.saturating_sub(confirmations)
}

pub async fn scan_block<P>(provider: &P, db: &DatabaseConnection, block_number: u64) -> Result<()>
where
    P: Provider,
{
    let block = provider
        .get_block_by_number(BlockNumberOrTag::Number(block_number))
        .full()
        .await?
        .wrap_err_with(|| format!("block {block_number} not found"))?;

    let transaction_count = block.transactions.len();
    let block_hash = hash_to_string(block.header.hash);
    let block_model = entities::block::ActiveModel {
        chain_id: Set(CHAIN_ID),
        number: Set(i64::try_from(block.header.number)?),
        hash: Set(block_hash.clone()),
        parent_hash: Set(hash_to_string(block.header.parent_hash)),
        timestamp: Set(i64::try_from(block.header.timestamp)?),
        transaction_count: Set(i32::try_from(transaction_count)?),
    };

    entities::block::Entity::insert(block_model)
        .on_conflict(
            OnConflict::columns([
                entities::block::Column::ChainId,
                entities::block::Column::Number,
            ])
            .update_columns([
                entities::block::Column::Hash,
                entities::block::Column::ParentHash,
                entities::block::Column::Timestamp,
                entities::block::Column::TransactionCount,
            ])
            .to_owned(),
        )
        .exec(db)
        .await?;

    let block_number = i64::try_from(block.header.number)?;
    for tx in block.transactions.into_transactions() {
        let from = tx.from();
        let to = tx_to_address(tx.kind());
        let tx_model = entities::transaction::ActiveModel {
            chain_id: Set(CHAIN_ID),
            hash: Set(hash_to_string(tx.tx_hash())),
            block_number: Set(block_number),
            block_hash: Set(block_hash.clone()),
            transaction_index: Set(i32::try_from(tx.transaction_index().unwrap_or_default())?),
            from_address: Set(address_to_string(from)),
            to_address: Set(to.map(address_to_string)),
            nonce: Set(i64::try_from(tx.nonce())?),
            value_wei: Set(tx.value().to_string()),
            gas_limit: Set(i64::try_from(tx.gas_limit())?),
        };

        entities::transaction::Entity::insert(tx_model)
            .on_conflict(
                OnConflict::columns([
                    entities::transaction::Column::ChainId,
                    entities::transaction::Column::Hash,
                ])
                .update_columns([
                    entities::transaction::Column::BlockNumber,
                    entities::transaction::Column::BlockHash,
                    entities::transaction::Column::TransactionIndex,
                    entities::transaction::Column::FromAddress,
                    entities::transaction::Column::ToAddress,
                    entities::transaction::Column::Nonce,
                    entities::transaction::Column::ValueWei,
                    entities::transaction::Column::GasLimit,
                ])
                .to_owned(),
            )
            .exec(db)
            .await?;
    }

    eprintln!("stored block {block_number} with {transaction_count} txs");
    Ok(())
}

fn tx_to_address(kind: TxKind) -> Option<Address> {
    match kind {
        TxKind::Call(address) => Some(address),
        TxKind::Create => None,
    }
}

fn address_to_string(address: Address) -> String {
    format!("{address:#x}")
}

fn hash_to_string(hash: B256) -> String {
    format!("{hash:#x}")
}
