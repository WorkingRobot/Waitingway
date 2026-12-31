use super::utils::{autocomplete_world, create_travel_embed};
use super::Context;
use super::Error;
use crate::{
    discord::utils::{COLOR_ERROR, COLOR_SUCCESS},
    storage::{
        db,
        game::worlds::{self, Datacenter, World},
    },
    subscriptions::{Endpoint, Subscriber},
};
use ::serenity::all::CreateEmbed;
use poise::CreateReply;

#[poise::command(
    slash_command,
    install_context = "Guild|User",
    interaction_context = "Guild|BotDm|PrivateChannel",
    rename = "remind",
    subcommands("datacenter", "world")
)]
#[allow(clippy::unused_async)]
pub async fn subscribe(_: Context<'_>) -> Result<(), Error> {
    Ok(())
}

/// Send a reminder when DC travel is available to a datacenter
#[poise::command(slash_command)]
async fn datacenter(
    ctx: Context<'_>,
    #[description = "Datacenter to remind for"] datacenter: Datacenter,
) -> Result<(), Error> {
    subscribe_datacenter(ctx, datacenter, false).await
}

pub async fn subscribe_datacenter(
    ctx: Context<'_>,
    datacenter: Datacenter,
    ephemeral: bool,
) -> Result<(), Error> {
    let client = ctx.data();
    let db = client.db();
    let config = client.config();
    let subscriptions = client.subscriptions();
    let status = db::travel::get_travel_states_by_datacenter_id(db, vec![datacenter.id]).await?;
    let response = if status.is_empty() {
        create_travel_embed(&datacenter.to_string(), vec![], &config.emotes).color(COLOR_ERROR)
    } else if status.iter().any(|(_, status)| !*status) {
        let travel_data = worlds::get_data();
        let datacenter = travel_data
            .get_datacenter_by_id(datacenter.id)
            .ok_or(Error::UnknownDatacenter)?;
        let worlds = status
            .into_iter()
            .map(|(world_id, status)| {
                travel_data
                    .get_world_by_id(world_id)
                    .map(|v| (v, status))
                    .ok_or(Error::UnknownWorld)
            })
            .collect::<Result<Vec<_>, _>>()?;

        create_travel_embed(&datacenter.to_string(), worlds, &config.emotes)
            .description("This datacenter is aleady open for travel.")
            .color(COLOR_ERROR)
    } else {
        let success = subscriptions
            .subscribe(
                Endpoint::Datacenter(datacenter.id),
                Subscriber::Discord(ctx.author().id.get()),
            )
            .await?;

        if success {
            CreateEmbed::new()
                .title(format!("Subscribed to {}", datacenter))
                .description("You will be reminded when this datacenter is open for travel.")
                .color(COLOR_SUCCESS)
        } else {
            CreateEmbed::new()
                .title(format!("Already subscribed to {}", datacenter))
                .description("You are already subscribed to this datacenter.")
                .color(COLOR_ERROR)
        }
    };
    ctx.send(
        CreateReply::default()
            .reply(true)
            .embed(response)
            .ephemeral(ephemeral),
    )
    .await?;
    Ok(())
}

/// Send a reminder when DC travel is available to a world
#[poise::command(slash_command)]
async fn world(
    ctx: Context<'_>,
    #[description = "World to remind for"]
    #[autocomplete = "autocomplete_world"]
    world: u16,
) -> Result<(), Error> {
    let world = worlds::get_data()
        .get_world_by_id(world)
        .cloned()
        .ok_or(Error::UnknownWorld)?;
    subscribe_world(ctx, world, false).await
}

pub async fn subscribe_world(ctx: Context<'_>, world: World, ephemeral: bool) -> Result<(), Error> {
    let client = ctx.data();
    let db = client.db();
    let config = client.config();
    let subscriptions = client.subscriptions();
    let status = db::travel::get_travel_states_by_world_id(db, vec![world.id])
        .await?
        .remove(&world.id);
    let response = if status.is_none() {
        create_travel_embed(&world.to_string(), vec![], &config.emotes).color(COLOR_ERROR)
    } else if status == Some(false) {
        create_travel_embed(&world.to_string(), vec![(&world, false)], &config.emotes)
            .description("This world is aleady open for travel.")
            .color(COLOR_ERROR)
    } else {
        let success = subscriptions
            .subscribe(
                Endpoint::World(world.id),
                Subscriber::Discord(ctx.author().id.get()),
            )
            .await?;

        if success {
            CreateEmbed::new()
                .title(format!("Subscribed to {}", world))
                .description("You will be reminded when this world is open for travel.")
                .color(COLOR_SUCCESS)
        } else {
            CreateEmbed::new()
                .title(format!("Already subscribed to {}", world))
                .description("You are already subscribed to this world.")
                .color(COLOR_ERROR)
        }
    };
    ctx.send(
        CreateReply::default()
            .reply(true)
            .embed(response)
            .ephemeral(ephemeral),
    )
    .await?;

    Ok(())
}
