use crate::storage::{db::wrappers::DatabaseU16, game::content::ContentFinderInfo};
use sqlx::{Error, PgPool, QueryBuilder};
use std::collections::HashMap;

pub async fn upsert_contents(pool: &PgPool, contents: &[ContentFinderInfo]) -> Result<(), Error> {
    let mut duty_ids = HashMap::new();
    for content in contents {
        let id = duty_ids
            .entry((&content.info.name, &content.info.content_type.name))
            .or_insert(content.id);
        *id = content.id.min(*id);
    }

    let mut query_builder = QueryBuilder::new(
        r#"--sql;
            INSERT INTO contents (content_id, level, expansion_id, duty_id)
            "#,
    );
    query_builder.push_values(contents, |mut b, content| {
        let duty_id = duty_ids[&(&content.info.name, &content.info.content_type.name)];
        b.push_bind(DatabaseU16(content.id).as_db())
            .push_bind(DatabaseU16(content.info.level.into()).as_db())
            .push_bind(DatabaseU16(content.expansion_id).as_db())
            .push_bind(DatabaseU16(duty_id).as_db());
    });
    query_builder.push(
        r#"
        ON CONFLICT (content_id) DO UPDATE
            SET level = EXCLUDED.level,
                expansion_id = EXCLUDED.expansion_id,
                duty_id = EXCLUDED.duty_id"#,
    );
    query_builder.build().execute(pool).await?;

    Ok(())
}
