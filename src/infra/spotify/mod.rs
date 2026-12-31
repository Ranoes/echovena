//! Spotify through the official client's internal API, over a librespot session.

mod browse;
mod cast;
mod catalog;
pub mod credentials;
mod json;
mod lan;
mod library;
mod listening;
#[cfg(test)]
mod live_tests;
pub mod lyrics;
mod metadata;
mod player;
pub(crate) mod playlists;
pub(crate) mod router;
pub(crate) mod search;
pub mod session;
pub mod sync_export;
mod zeroconf;

pub use router::route;
