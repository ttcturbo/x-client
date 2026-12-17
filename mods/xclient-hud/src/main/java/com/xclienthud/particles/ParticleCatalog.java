package com.xclienthud.particles;

import java.util.ArrayList;
import java.util.Comparator;
import java.util.HashMap;
import java.util.List;
import java.util.Locale;
import java.util.Map;
import java.util.Set;
import net.minecraft.core.registries.BuiltInRegistries;
import net.minecraft.resources.Identifier;
import net.minecraft.world.item.Item;
import net.minecraft.world.item.ItemStack;
import net.minecraft.world.item.Items;

/**
 * Every particle in the game sorted into easy categories, with plain-English names. Particles from
 * other mods go in "Modded", and any vanilla particle not listed here lands in "Other".
 */
public final class ParticleCatalog {
	public enum Category {
		ALL("All", Items.NETHER_STAR),
		/** Not a real group: the particles you starred. */
		FAVORITES("Favorites", Items.GOLDEN_APPLE),
		PVP("PvP", Items.IRON_SWORD),
		POTIONS("Potions", Items.POTION),
		EXPLOSIONS("Explosions", Items.TNT),
		FIRE("Fire & Smoke", Items.CAMPFIRE),
		BLOCKS("Blocks & Items", Items.GRASS_BLOCK),
		WATER("Water & Weather", Items.WATER_BUCKET),
		DRIPS("Drips", Items.POINTED_DRIPSTONE),
		NATURE("Nature & Leaves", Items.OAK_SAPLING),
		MOBS("Mobs & Villagers", Items.EMERALD),
		SCULK("Sculk & Trials", Items.SCULK_SHRIEKER),
		MAGIC("Magic & Portals", Items.ENCHANTING_TABLE),
		REDSTONE("Redstone & Dust", Items.REDSTONE),
		OTHER("Other", Items.BOOK),
		MODDED("Modded", Items.CRAFTING_TABLE),
		/** Not a real group: shows every particle you've changed from Normal. */
		CHANGED("Changed", Items.WRITABLE_BOOK);

		public final String label;
		private final Item icon;

		Category(final String label, final Item icon) {
			this.label = label;
			this.icon = icon;
		}

		public ItemStack icon() {
			return stackOf(icon);
		}
	}

	public record Entry(String id, String name, Category category, Item iconItem, String searchText) {
		public ItemStack icon() {
			return stackOf(iconItem);
		}
	}

	private static final Map<Item, ItemStack> STACKS = new HashMap<>();

	/**
	 * The picture for an item, or null if it can't be made yet (26.1+ only allows item stacks once
	 * the game has finished loading). Pictures are only drawn when there is one.
	 */
	public static ItemStack stackOf(final Item item) {
		ItemStack stack = STACKS.get(item);
		if (stack == null) {
			try {
				stack = new ItemStack(item);
			} catch (RuntimeException e) {
				return null;
			}
			STACKS.put(item, stack);
		}
		return stack;
	}

	private record Info(Category category, String name) {
	}

	private static final Map<String, Info> VANILLA = new HashMap<>();
	/** Particles that live in another category but also matter in a fight, so PvP lists them too. */
	private static final Set<String> PVP_EXTRAS = Set.of(
		"minecraft:explosion", "minecraft:explosion_emitter", "minecraft:item", "minecraft:totem_of_undying",
		"minecraft:gust", "minecraft:small_gust", "minecraft:gust_emitter_large", "minecraft:gust_emitter_small",
		"minecraft:instant_effect", "minecraft:effect", "minecraft:entity_effect", "minecraft:dust_pillar",
		"minecraft:firework", "minecraft:poof");
	/** A picture for particles that have an obvious one; the rest use their category's. */
	private static final Map<String, Item> ICONS = new HashMap<>();

	static {
		put(Category.POTIONS,
			"effect", "Potion Sparkles (splash potions)",
			"entity_effect", "Potion Swirls (on players and mobs)",
			"instant_effect", "Instant Health / Damage Sparkles",
			"witch", "Witch Magic",
			"dragon_breath", "Dragon's Breath");
		put(Category.EXPLOSIONS,
			"explosion_emitter", "Big Explosion (TNT, Creepers)",
			"explosion", "Explosion Puffs",
			"poof", "Poof (when a mob dies)",
			"firework", "Firework Sparks",
			"flash", "Firework Flash",
			"gust", "Wind Charge Gust",
			"small_gust", "Small Gust",
			"gust_emitter_large", "Big Gust Burst (Breeze)",
			"gust_emitter_small", "Small Gust Burst",
			"sonic_boom", "Warden Sonic Boom");
		put(Category.FIRE,
			"flame", "Flames (torches, furnaces, spawners)",
			"small_flame", "Small Flames (candles)",
			"soul_fire_flame", "Soul Fire Flames",
			"copper_fire_flame", "Copper Torch Flames",
			"smoke", "Smoke",
			"large_smoke", "Large Smoke",
			"white_smoke", "White Smoke",
			"cloud", "Clouds (evaporating water, horse jumps)",
			"campfire_cosy_smoke", "Campfire Smoke",
			"campfire_signal_smoke", "Signal Fire Smoke (hay bale)",
			"lava", "Lava Pops",
			"ash", "Ash (Basalt Deltas)",
			"white_ash", "White Ash (Basalt Deltas)",
			"noxious_gas", "Noxious Gas",
			"noxious_gas_cloud", "Noxious Gas Cloud");
		put(Category.PVP,
			"crit", "Critical Hit Stars",
			"enchanted_hit", "Enchanted Hit (Sharpness etc.)",
			"damage_indicator", "Damage Hearts",
			"sweep_attack", "Sword Sweep");
		put(Category.BLOCKS,
			"block", "Block Bits (breaking, running, landing)",
			"item", "Food & Item Bits (eating, broken tools)",
			"falling_dust", "Falling Dust (sand, gravel)",
			"block_marker", "Barrier / Light Block Marker",
			"dust_plume", "Dust Plume (decorated pot)",
			"dust_pillar", "Dust Pillar (mace smash)",
			"block_crumble", "Block Crumble (creaking)",
			"item_slime", "Slimeball Bits",
			"item_cobweb", "Cobweb Bits",
			"item_snowball", "Snowball Bits",
			"wax_on", "Wax On (honeycomb)",
			"wax_off", "Wax Off (axe)",
			"scrape", "Copper Scrape (axe)",
			"egg_crack", "Egg Crack (sniffer, turtle)",
			"composter", "Composter");
		put(Category.WATER,
			"rain", "Rain Splashes",
			"splash", "Water Splash",
			"bubble", "Bubbles",
			"bubble_pop", "Bubble Pop",
			"bubble_column_up", "Bubble Column (soul sand)",
			"current_down", "Down Current (magma block)",
			"underwater", "Underwater Specks",
			"fishing", "Fishing Bobber Wake",
			"nautilus", "Conduit",
			"dolphin", "Dolphin Trail",
			"squid_ink", "Squid Ink",
			"glow_squid_ink", "Glow Squid Ink",
			"snowflake", "Snowflakes (powder snow)",
			"sulfur_bubbles", "Sulfur Bubbles",
			"geyser", "Geyser",
			"geyser_base", "Geyser Base",
			"geyser_plume", "Geyser Plume",
			"geyser_poof", "Geyser Poof");
		put(Category.DRIPS,
			"dripping_water", "Dripping Water",
			"falling_water", "Falling Water",
			"dripping_lava", "Dripping Lava",
			"falling_lava", "Falling Lava",
			"landing_lava", "Landing Lava",
			"dripping_honey", "Dripping Honey",
			"falling_honey", "Falling Honey",
			"landing_honey", "Landing Honey",
			"falling_nectar", "Falling Nectar (bees)",
			"dripping_obsidian_tear", "Crying Obsidian Drip",
			"falling_obsidian_tear", "Crying Obsidian Falling",
			"landing_obsidian_tear", "Crying Obsidian Landing",
			"dripping_dripstone_water", "Dripstone Water Drip",
			"falling_dripstone_water", "Dripstone Water Falling",
			"dripping_dripstone_lava", "Dripstone Lava Drip",
			"falling_dripstone_lava", "Dripstone Lava Falling");
		put(Category.NATURE,
			"tinted_leaves", "Falling Leaves",
			"cherry_leaves", "Cherry Petals",
			"pale_oak_leaves", "Pale Oak Leaves",
			"red_poplar_leaves", "Red Poplar Leaves",
			"orange_poplar_leaves", "Orange Poplar Leaves",
			"yellow_poplar_leaves", "Yellow Poplar Leaves",
			"spore_blossom_air", "Spore Blossom (floating)",
			"falling_spore_blossom", "Spore Blossom (falling)",
			"crimson_spore", "Crimson Spores",
			"warped_spore", "Warped Spores",
			"mycelium", "Mycelium Specks",
			"firefly", "Fireflies");
		put(Category.MOBS,
			"heart", "Hearts (breeding, taming)",
			"happy_villager", "Green Sparkles (bone meal, trading)",
			"angry_villager", "Angry Villager Clouds",
			"note", "Music Notes",
			"sneeze", "Panda Sneeze",
			"spit", "Llama Spit",
			"elder_guardian", "Elder Guardian Ghost",
			"glow", "Glow Squid Glow",
			"infested", "Infested Block Silverfish",
			"pause_mob_growth", "Pause Mob Growth",
			"reset_mob_growth", "Reset Mob Growth",
			"sulfur_cube_goo", "Sulfur Cube Goo");
		put(Category.SCULK,
			"sculk_soul", "Sculk Souls",
			"sculk_charge", "Sculk Charge",
			"sculk_charge_pop", "Sculk Charge Pop",
			"shriek", "Shrieker Rings",
			"vibration", "Vibrations",
			"soul", "Souls (soul sand speed)",
			"trial_spawner_detection", "Trial Spawner Flames",
			"trial_spawner_detection_ominous", "Ominous Trial Spawner Flames",
			"vault_connection", "Vault Connection",
			"ominous_spawning", "Ominous Spawning",
			"raid_omen", "Raid Omen",
			"trial_omen", "Trial Omen");
		put(Category.MAGIC,
			"enchant", "Enchanting Table Letters",
			"portal", "Portal Particles (Nether portal, Endermen)",
			"reverse_portal", "Reverse Portal (crying obsidian)",
			"end_rod", "End Rod Sparkles",
			"totem_of_undying", "Totem of Undying",
			"electric_spark", "Electric Sparks (lightning rod)",
			"trail", "Trail (creaking heart)");
		put(Category.REDSTONE,
			"dust", "Redstone Dust (and colored dust)",
			"dust_color_transition", "Color Changing Dust (sculk sensor)");
	}

	static {
		icon(Items.TNT, "explosion_emitter");
		icon(Items.GUNPOWDER, "explosion");
		icon(Items.FIREWORK_ROCKET, "firework", "flash");
		icon(Items.ZOMBIE_HEAD, "poof");
		icon(Items.WIND_CHARGE, "gust", "small_gust", "gust_emitter_large", "gust_emitter_small");
		icon(Items.ECHO_SHARD, "sonic_boom");
		icon(Items.TORCH, "flame");
		icon(Items.CANDLE, "small_flame");
		icon(Items.SOUL_TORCH, "soul_fire_flame");
		icon(Items.LAVA_BUCKET, "lava", "dripping_lava", "falling_lava", "landing_lava");
		icon(Items.BASALT, "ash", "white_ash");
		icon(Items.HAY_BLOCK, "campfire_signal_smoke");
		icon(Items.DIAMOND_SWORD, "sweep_attack");
		icon(Items.ENCHANTED_BOOK, "enchanted_hit");
		icon(Items.COOKED_BEEF, "item");
		icon(Items.SAND, "falling_dust");
		icon(Items.BARRIER, "block_marker");
		icon(Items.DECORATED_POT, "dust_plume");
		icon(Items.MACE, "dust_pillar");
		icon(Items.SLIME_BALL, "item_slime");
		icon(Items.COBWEB, "item_cobweb");
		icon(Items.SNOWBALL, "item_snowball", "snowflake");
		icon(Items.HONEYCOMB, "wax_on", "falling_nectar");
		icon(Items.IRON_AXE, "wax_off", "scrape");
		icon(Items.SNIFFER_EGG, "egg_crack");
		icon(Items.COMPOSTER, "composter");
		icon(Items.FISHING_ROD, "fishing");
		icon(Items.CONDUIT, "nautilus");
		icon(Items.INK_SAC, "squid_ink");
		icon(Items.GLOW_INK_SAC, "glow_squid_ink", "glow");
		icon(Items.HONEY_BOTTLE, "dripping_honey", "falling_honey", "landing_honey");
		icon(Items.CRYING_OBSIDIAN, "dripping_obsidian_tear", "falling_obsidian_tear", "landing_obsidian_tear", "reverse_portal");
		icon(Items.POINTED_DRIPSTONE, "dripping_dripstone_water", "falling_dripstone_water", "dripping_dripstone_lava", "falling_dripstone_lava");
		icon(Items.CHERRY_LEAVES, "cherry_leaves");
		icon(Items.PALE_OAK_LEAVES, "pale_oak_leaves");
		icon(Items.SPORE_BLOSSOM, "spore_blossom_air", "falling_spore_blossom");
		icon(Items.CRIMSON_FUNGUS, "crimson_spore");
		icon(Items.WARPED_FUNGUS, "warped_spore");
		icon(Items.MYCELIUM, "mycelium");
		icon(Items.FIREFLY_BUSH, "firefly");
		icon(Items.BONE_MEAL, "happy_villager");
		icon(Items.POPPY, "heart");
		icon(Items.NOTE_BLOCK, "note");
		icon(Items.BAMBOO, "sneeze");
		icon(Items.LEAD, "spit");
		icon(Items.PRISMARINE_SHARD, "elder_guardian");
		icon(Items.STONE_BRICKS, "infested");
		icon(Items.SCULK_CATALYST, "sculk_soul", "sculk_charge", "sculk_charge_pop");
		icon(Items.SCULK_SENSOR, "vibration", "dust_color_transition");
		icon(Items.SOUL_SAND, "soul");
		icon(Items.TRIAL_SPAWNER, "trial_spawner_detection", "trial_spawner_detection_ominous");
		icon(Items.VAULT, "vault_connection");
		icon(Items.OMINOUS_BOTTLE, "ominous_spawning", "raid_omen", "trial_omen");
		icon(Items.OBSIDIAN, "portal");
		icon(Items.END_ROD, "end_rod");
		icon(Items.TOTEM_OF_UNDYING, "totem_of_undying");
		icon(Items.COPPER_INGOT, "electric_spark");
		icon(Items.CREAKING_HEART, "trail", "block_crumble");
		icon(Items.DRAGON_BREATH, "dragon_breath");
		icon(Items.SPLASH_POTION, "effect", "instant_effect");
	}

	private static List<Entry> entries;

	private ParticleCatalog() {
	}

	private static void icon(final Item item, final String... ids) {
		for (String id : ids) {
			ICONS.put(id, item);
		}
	}

	private static void put(final Category category, final String... idsAndNames) {
		for (int i = 0; i < idsAndNames.length; i += 2) {
			VANILLA.put(idsAndNames[i], new Info(category, idsAndNames[i + 1]));
		}
	}

	/** Every registered particle, vanilla first in category order, then by name. */
	public static List<Entry> entries() {
		if (entries == null) {
			List<Entry> list = new ArrayList<>();
			for (Identifier id : BuiltInRegistries.PARTICLE_TYPE.keySet()) {
				list.add(entryFor(id));
			}
			list.sort(Comparator.comparing((Entry e) -> e.category().ordinal()).thenComparing(Entry::name));
			entries = List.copyOf(list);
		}
		return entries;
	}

	/** True if the entry shows up under this category. */
	public static boolean inCategory(final Entry entry, final Category category) {
		return switch (category) {
			case ALL -> true;
			case FAVORITES -> ParticleSettings.isFavorite(entry.id());
			case CHANGED -> ParticleSettings.get(entry.id()) != ParticleLevel.NORMAL;
			case PVP -> entry.category() == category || PVP_EXTRAS.contains(entry.id());
			default -> entry.category() == category;
		};
	}

	public static int count(final Category category) {
		int count = 0;
		for (Entry entry : entries()) {
			if (inCategory(entry, category)) {
				count++;
			}
		}
		return count;
	}

	private static Entry entryFor(final Identifier id) {
		String path = id.getPath();
		Info info = "minecraft".equals(id.getNamespace()) ? VANILLA.get(path) : null;
		Category category = info != null ? info.category()
			: "minecraft".equals(id.getNamespace()) ? Category.OTHER : Category.MODDED;
		String name = info != null ? info.name() : titleCase(path);
		String full = id.toString();
		Item icon = info != null ? ICONS.getOrDefault(path, category.icon) : category.icon;
		return new Entry(full, name, category, icon,(name + " " + full + " " + category.label).toLowerCase(Locale.ROOT));
	}

	/** "dripping_water" becomes "Dripping Water". */
	private static String titleCase(final String path) {
		StringBuilder out = new StringBuilder();
		for (String word : path.split("[_/.]")) {
			if (word.isEmpty()) {
				continue;
			}
			if (!out.isEmpty()) {
				out.append(' ');
			}
			out.append(Character.toUpperCase(word.charAt(0))).append(word.substring(1));
		}
		return out.toString();
	}
}
