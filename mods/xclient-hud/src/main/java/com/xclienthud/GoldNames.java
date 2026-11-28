package com.xclienthud;

import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.HashSet;
import java.util.Locale;
import java.util.Set;
import java.util.UUID;
import java.util.regex.Matcher;
import java.util.regex.Pattern;

public final class GoldNames {
   private static final long RELOAD_MS = 2000L;
   private static final Pattern UUID_PAT = Pattern.compile("[0-9a-fA-F]{8}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{12}");
   private static final Pattern NAME_PAT = Pattern.compile("\"([A-Za-z0-9_]{3,16})\"");
   private static long lastReloadAt;
   private static final Set<UUID> UUIDS = new HashSet<>();
   private static final Set<String> NAMES = new HashSet<>();

   private GoldNames() {
   }

   public static void tick() {
      long now = System.currentTimeMillis();
      if (now - lastReloadAt >= 2000L) {
         lastReloadAt = now;
         reload();
      }
   }

   public static boolean isGold(UUID uuid, String name) {
      return uuid != null && UUIDS.contains(uuid) ? true : name != null && !name.isBlank() && NAMES.contains(name.toLowerCase(Locale.ROOT));
   }

   private static void reload() {
      try {
         Path dir = ModMenuPrefs.xclientDir();
         Files.createDirectories(dir);
         Path file = dir.resolve("gold-names.json");
         if (!Files.isRegularFile(file)) {
            String seed = "{\n  \"_readme\": \"X Client gold names (client-side only). Add creator/helper UUIDs or names.\",\n  \"uuids\": [],\n  \"names\": []\n}\n";
            Files.writeString(file, seed, StandardCharsets.UTF_8);
         }

         String raw = Files.readString(file, StandardCharsets.UTF_8);
         UUIDS.clear();
         NAMES.clear();
         Matcher um = UUID_PAT.matcher(raw);

         while (um.find()) {
            try {
               UUIDS.add(UUID.fromString(um.group()));
            } catch (Exception var8) {
            }
         }

         int namesIdx = raw.toLowerCase(Locale.ROOT).indexOf("\"names\"");
         String nameSlice = namesIdx >= 0 ? raw.substring(namesIdx) : "";
         Matcher nm = NAME_PAT.matcher(nameSlice);

         while (nm.find()) {
            String n = nm.group(1);
            if (!"names".equalsIgnoreCase(n) && !"uuids".equalsIgnoreCase(n) && !"_readme".equalsIgnoreCase(n)) {
               NAMES.add(n.toLowerCase(Locale.ROOT));
            }
         }
      } catch (Exception var9) {
      }
   }
}
