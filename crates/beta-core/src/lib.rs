//! Data and simulation core for Minecraft Beta 1.7.3.
//!
//! This initial crate establishes the workspace boundary. Game behavior and Java
//! compatibility will be added in small, independently verified tasks.

pub mod armor_damage;
pub mod armor_equipment;
pub mod attack_item;
pub mod basic_crafting;
pub mod biome;
pub mod birch_generator;
pub mod birch_scene;
pub mod block;
pub mod block_drop;
pub mod block_wear;
pub mod chest_nbt;
pub mod chest_session;
pub mod chest_transfer;
pub mod chunk;
pub mod chunk_edit;
pub mod column_growth;
pub mod crafting;
pub mod crop_growth;
pub mod death;
pub mod dimensions;
pub mod drowning;
pub mod entities;
pub mod entities_combat;
pub mod fall_damage;
pub mod falling_entity_tick;
pub mod farmland_tick;
pub mod fire_block;
pub mod fire_tick;
pub mod fluids;
pub mod food;
pub mod furnace;
pub mod geometry;
pub mod grass_tick;
pub mod height_map;
pub mod item_entities;
pub mod item_pickup;
pub mod item_tick;
pub mod items;
pub mod java_compat;
pub mod java_random;
pub mod leaf_decay;
pub mod leaf_leaf_mark;
pub mod light;
pub mod log_leaf_mark;
pub mod math;
pub mod mining;
pub mod motion;
pub mod mushroom_tick;
pub mod nbt;
pub mod noise;
pub mod peaceful_regen;
pub mod random_block_runtime;
pub mod random_chunk_tick;
pub mod random_tick;
pub mod redstone;
pub mod region;
pub mod region_edit;
pub mod sand_fall;
pub mod sapling_birch_scene;
pub mod sapling_generator;
pub mod sapling_tick;
pub mod save;
pub mod table_crafting;
pub mod tick_queue;
pub mod torch_shape;
pub mod water;
pub mod weather;
pub mod wheat_drop;
pub mod world;
pub mod worldgen;

#[cfg(test)]
mod light_queue_model;
