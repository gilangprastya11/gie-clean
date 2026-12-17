//! gie-clean: finds what is really using space on a Windows PC, explains it, and deletes
//! only what the user picks and approves.
//!
//! Scanning (`scan`, `detect`, `walk`) only reads. Deleting lives in `clean` alone.

pub mod clean;
pub mod detect;
pub mod env;
pub mod model;
pub mod report;
pub mod scan;
pub mod state;
pub mod steam;
pub mod walk;
pub mod win;
