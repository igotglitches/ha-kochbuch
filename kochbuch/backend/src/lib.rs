//! Kochbuch: personal cookbook add-on for Home Assistant (backend).

pub mod api;
pub mod capture;
pub mod config;
pub mod cooklang;
pub mod drafts;
pub mod homeassistant;
pub mod images;
pub mod json_file;
pub mod pins;
pub mod py;
pub mod samples;
pub mod scaling;
pub mod shopping;
pub mod store;
pub mod tags;
pub mod yaml;

pub use api::{create_app, web_client};
