//! 4K photos from GTA VI's Photo Studio, for launchers that do not make them: beside the photo the launcher saves, one of twice the size each way,
//! joined of pieces that the game drew itself, without DLSS ([`player::photo_4k`]). For the game's build 1.0.2.1, as a plugin of ViceHook. No key: it
//! begins with Photo Studio's own save.
//!
//! Where the launcher makes such photos itself the plugin does nothing (`PHOTO4K_FORCE=1`: it does all the same).
//!
//! From our own version of Tequila (GPL-3.0-or-later), whose places in the game for the upscaler and the effects come from Tequila, Darner, VODKA and
//! VI-Patch; `shell/grab.h` from our Video Editor, after ViceEditor (MIT). MinHook: BSD-2-Clause.
#![allow(clippy::missing_safety_doc)]
mod card;
mod engine;
mod hooks;
mod log;
mod panels;
mod player;
mod render;

#[cfg(not(test))]
mod plugin;
