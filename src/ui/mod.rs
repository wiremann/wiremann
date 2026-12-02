pub mod animations;
pub mod assets;
pub mod components;
pub mod global_keybinds;
pub mod helpers;
pub mod pages;
pub mod popout;
pub mod res_handler;
pub mod theme;
pub mod theme_definition;
pub mod theme_manager;
pub mod wiremann;

use thiserror::Error;

#[derive(Debug, Error)]
pub enum UiError {}
