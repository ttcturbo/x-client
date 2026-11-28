package com.tungsahur;

import com.google.gson.Gson;
import com.google.gson.GsonBuilder;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import net.fabricmc.loader.api.FabricLoader;

/** Settings, saved to config/tungsahur.json. */
public final class Config {
   private static final Gson GSON = new GsonBuilder().setPrettyPrinting().create();
   private static Config instance = new Config();

   /** Tung Tung Sahur bonks whoever you kill. */
   public boolean killEffect = true;
   /** Also play it when you kill mobs, not just players. */
   public boolean killEffectMobs = false;

   public static Config get() {
      return instance;
   }

   private static Path file() {
      return FabricLoader.getInstance().getConfigDir().resolve("tungsahur.json");
   }

   public static void load() {
      try {
         Path f = file();
         if (Files.exists(f)) {
            Config c = GSON.fromJson(Files.readString(f, StandardCharsets.UTF_8), Config.class);
            if (c != null) {
               instance = c;
            }
         }
      } catch (Exception e) {
         TungSahurClient.LOG.warn("Couldn't read tungsahur.json, using defaults", e);
      }
   }

   public static void save() {
      try {
         Files.createDirectories(file().getParent());
         Files.writeString(file(), GSON.toJson(instance), StandardCharsets.UTF_8);
      } catch (Exception e) {
         TungSahurClient.LOG.warn("Couldn't save tungsahur.json", e);
      }
   }
}
