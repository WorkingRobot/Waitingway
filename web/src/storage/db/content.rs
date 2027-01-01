use crate::storage::{db::wrappers::DatabaseU16, game::content::ContentFinderInfo};
use sqlx::{Error, PgPool, QueryBuilder};

pub async fn upsert_contents(pool: &PgPool, contents: &[ContentFinderInfo]) -> Result<(), Error> {
    let mut query_builder = QueryBuilder::new(
        r#"--sql;
            INSERT INTO contents (content_id, level, expansion_id)
            "#,
    );
    query_builder.push_values(contents, |mut b, content| {
        b.push_bind(DatabaseU16(content.id).as_db())
            .push_bind(DatabaseU16(content.info.level.into()).as_db())
            .push_bind(DatabaseU16(content.expansion_id).as_db());
    });
    query_builder.push(
        r#"
        ON CONFLICT (content_id) DO UPDATE
            SET level = EXCLUDED.level,
                expansion_id = EXCLUDED.expansion_id"#,
    );
    query_builder.build().execute(pool).await?;

    Ok(())
}
