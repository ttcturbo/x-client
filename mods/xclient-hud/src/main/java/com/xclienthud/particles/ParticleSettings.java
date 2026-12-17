package com.xclienthud.particles;

import com.google.gson.Gson;
import com.google.gson.GsonBuilder;
import com.google.gson.JsonArray;
import com.google.gson.JsonObject;
import java.io.IOException;
import java.io.Reader;
import java.io.Writer;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.Collection;
import java.util.IdentityHashMap;
import java.util.List;
import java.util.Map;
import java.util.Set;
import java.util.TreeMap;
import java.util.TreeSet;
import java.util.concurrent.ThreadLocalRandom;
import com.xclienthud.ModMenuPrefs;
import com.xclienthud.XClientHudClient;
import net.fabricmc.loader.api.FabricLoader;
import net.minecraft.core.particles.ParticleType;
import net.minecraft.core.registries.BuiltInRegistries;
import net.minecraft.resources.Identifier;

/**
 * The level picked for each particle, saved to config/particleeditor.json. Particles that are on
 * Normal are left out of the file.
 */
public final class ParticleSettings {
	private static final Gson GSON = new GsonBuilder().setPrettyPrinting().create();
	private static final Path FILE = FabricLoader.getInstance().getConfigDir().resolve("particleeditor.json");

	/** Particle id (like "minecraft:explosion") to level. */
	private static final Map<String, ParticleLevel> LEVELS = new TreeMap<>();
	/** Looked up for every particle spawned, so it is cached by type instead of by id. */
	private static final Map<ParticleType<?>, ParticleLevel> CACHE = new IdentityHashMap<>();
	/** Particle ids you starred. */
	private static final Set<String> FAVORITES = new TreeSet<>();

	/** With the separate Particle Editor mod installed too, that one does the work, so nothing is counted twice. */
	private static final boolean STANDALONE = FabricLoader.getInstance().isModLoaded("particleeditor");

	private ParticleSettings() {
	}

	public static boolean isFavorite(final String id) {
		return FAVORITES.contains(id);
	}

	public static void toggleFavorite(final String id) {
		if (!FAVORITES.remove(id)) {
			FAVORITES.add(id);
		}
		save();
	}

	public static ParticleLevel get(final String id) {
		return LEVELS.getOrDefault(id, ParticleLevel.NORMAL);
	}

	/** The level to use in the game right now: Normal for everything while the module is off. */
	public static ParticleLevel get(final ParticleType<?> type) {
		if (STANDALONE || !ModMenuPrefs.on("particle_editor")) {
			return ParticleLevel.NORMAL;
		}
		ParticleLevel level = CACHE.get(type);
		if (level == null) {
			Identifier id = BuiltInRegistries.PARTICLE_TYPE.getKey(type);
			level = id == null ? ParticleLevel.NORMAL : get(id.toString());
			CACHE.put(type, level);
		}
		return level;
	}

	public static void set(final String id, final ParticleLevel level) {
		setAll(List.of(id), level);
	}

	public static void setAll(final Collection<String> ids, final ParticleLevel level) {
		for (String id : ids) {
			if (level == ParticleLevel.NORMAL) {
				LEVELS.remove(id);
			} else {
				LEVELS.put(id, level);
			}
		}
		CACHE.clear();
		save();
	}

	public static void resetAll() {
		LEVELS.clear();
		CACHE.clear();
		save();
	}

	public static boolean anyChanged() {
		return !LEVELS.isEmpty();
	}

	/** True if a particle of this type should be hidden this time (always on None, mostly on Decreased). */
	public static boolean shouldHide(final ParticleType<?> type) {
		return switch (get(type)) {
			case NONE -> true;
			case DECREASED -> ThreadLocalRandom.current().nextDouble() >= ParticleLevel.DECREASED_CHANCE;
			default -> false;
		};
	}

	public static void load() {
		LEVELS.clear();
		CACHE.clear();
		FAVORITES.clear();
		if (!Files.exists(FILE)) {
			return;
		}
		try (Reader reader = Files.newBufferedReader(FILE)) {
			JsonObject root = GSON.fromJson(reader, JsonObject.class);
			if (root == null) {
				return;
			}
			if (root.has("favorites")) {
				root.getAsJsonArray("favorites").forEach(id -> FAVORITES.add(id.getAsString()));
			}
			if (!root.has("particles")) {
				return;
			}
			for (Map.Entry<String, com.google.gson.JsonElement> entry : root.getAsJsonObject("particles").entrySet()) {
				try {
					LEVELS.put(entry.getKey(), ParticleLevel.valueOf(entry.getValue().getAsString()));
				} catch (IllegalArgumentException | IllegalStateException | UnsupportedOperationException ignored) {
					// An unknown level in a hand-edited file: leave that particle on Normal.
				}
			}
			LEVELS.values().removeIf(level -> level == ParticleLevel.NORMAL);
		} catch (IOException | RuntimeException e) {
			XClientHudClient.LOGGER.warn("Could not read {}, using normal particles", FILE, e);
		}
	}

	private static void save() {
		JsonObject particles = new JsonObject();
		LEVELS.forEach((id, level) -> particles.addProperty(id, level.name()));
		JsonArray favorites = new JsonArray();
		FAVORITES.forEach(favorites::add);
		JsonObject root = new JsonObject();
		root.add("particles", particles);
		root.add("favorites", favorites);
		try {
			Files.createDirectories(FILE.getParent());
			try (Writer writer = Files.newBufferedWriter(FILE)) {
				GSON.toJson(root, writer);
			}
		} catch (IOException e) {
			XClientHudClient.LOGGER.warn("Could not save {}", FILE, e);
		}
	}
}
