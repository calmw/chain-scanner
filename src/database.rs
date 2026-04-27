use eyre::{Context, ContextCompat, Result};
use sea_orm::{ConnectionTrait, Database, DatabaseConnection, DbBackend, Schema, Statement};
use url::Url;

use crate::entities;

pub async fn ensure_database(database_url: &str) -> Result<()> {
    let parsed = Url::parse(database_url).wrap_err("invalid database url")?;
    let database_name = parsed
        .path_segments()
        .and_then(|segments| segments.last())
        .filter(|name| !name.is_empty())
        .wrap_err("database url must include a database name")?
        .to_owned();

    let mut server_url = parsed;
    server_url.set_path("");
    server_url.set_query(None);

    let db = Database::connect(server_url.as_str()).await?;
    let database_name = database_name.replace('`', "``");
    db.execute(Statement::from_string(
        DbBackend::MySql,
        format!("CREATE DATABASE IF NOT EXISTS `{database_name}`"),
    ))
    .await?;

    Ok(())
}

pub async fn create_tables(db: &DatabaseConnection) -> Result<()> {
    let schema = Schema::new(DbBackend::MySql);

    let mut create_chains = schema.create_table_from_entity(entities::chain::Entity);
    create_chains.if_not_exists();
    db.execute(db.get_database_backend().build(&create_chains))
        .await?;

    let mut create_blocks = schema.create_table_from_entity(entities::block::Entity);
    create_blocks.if_not_exists();
    db.execute(db.get_database_backend().build(&create_blocks))
        .await?;

    let mut create_transactions = schema.create_table_from_entity(entities::transaction::Entity);
    create_transactions.if_not_exists();
    db.execute(db.get_database_backend().build(&create_transactions))
        .await?;

    Ok(())
}
