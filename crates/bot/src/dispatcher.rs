use std::sync::Arc;

use teloxide::dispatching::UpdateFilterExt;
use teloxide::dptree;
use teloxide::prelude::*;
use teloxide::types::Update;
use tracing::info;

use crate::commands::Command;
use crate::handlers;
use crate::BotState;

pub async fn run(state: BotState) -> anyhow::Result<()> {
    let state = Arc::new(state);
    let bot = state.teloxide_bot.clone();

    info!("Starting bot with long polling...");

    let handler = dptree::entry()
        .branch(
            Update::filter_message()
                .filter_command::<Command>()
                .endpoint(handlers::handle_command)
        )
        .branch(
            Update::filter_message()
                .endpoint(handlers::handle_message)
        )
        .branch(
            Update::filter_callback_query()
                .endpoint(handlers::handle_callback)
        )
        .branch(
            Update::filter_inline_query()
                .endpoint(handlers::handle_inline)
        );

    Dispatcher::builder(bot, handler)
        .dependencies(dptree::deps![state])
        .enable_ctrlc_handler()
        .build()
        .dispatch()
        .await;

    Ok(())
}
