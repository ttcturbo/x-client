package com.xclienthud;

import com.google.common.collect.HashMultimap;
import com.google.gson.JsonArray;
import com.google.gson.JsonElement;
import com.google.gson.JsonObject;
import com.google.gson.JsonParser;
import com.mojang.authlib.GameProfile;
import com.mojang.authlib.properties.Property;
import com.mojang.authlib.properties.PropertyMap;
import java.io.InputStream;
import java.net.HttpURLConnection;
import java.net.URI;
import java.nio.charset.StandardCharsets;
import java.util.Collection;
import java.util.Map;
import java.util.UUID;
import java.util.concurrent.ConcurrentHashMap;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;
import net.minecraft.client.Minecraft;
import net.minecraft.client.multiplayer.ClientPacketListener;
import net.minecraft.client.multiplayer.PlayerInfo;
import net.minecraft.client.resources.SkinManager;
import net.minecraft.world.entity.player.PlayerSkin;

public final class SkinRefresh {
   private static final long TICK_MS = 8000L;
   private static final long PLAYER_INTERVAL_MS = 60000L;
   private static final ExecutorService WORKERS = Executors.newFixedThreadPool(2, r -> {
      Thread t = new Thread(r, "xclient-skin-refresh");
      t.setDaemon(true);
      return t;
   });
   private static long lastTickAt;
   private static final Map<UUID, Long> lastFetchAt = new ConcurrentHashMap<>();
   private static final Map<UUID, PlayerSkin> skins = new ConcurrentHashMap<>();
   private static final Map<UUID, Boolean> inflight = new ConcurrentHashMap<>();

   private SkinRefresh() {
   }

   public static void tick(Minecraft mc) {
      if (mc != null && mc.player != null && mc.getConnection() != null) {
         long now = System.currentTimeMillis();
         if (now - lastTickAt >= 8000L) {
            lastTickAt = now;
            refreshListed(mc, now);
         }
      }
   }

   public static PlayerSkin override(PlayerInfo info, PlayerSkin current) {
      if (info == null) {
         return current;
      }

      try {
         UUID id = info.getProfile().id();
         PlayerSkin next = skins.get(id);
         return next != null ? next : current;
      } catch (Throwable ignored) {
         return current;
      }
   }

   private static void refreshListed(Minecraft mc, long now) {
      ClientPacketListener conn = mc.getConnection();
      if (conn != null) {
         Collection<PlayerInfo> players;
         try {
            players = conn.getListedOnlinePlayers();
         } catch (Throwable ignored) {
            return;
         }

         if (players != null && !players.isEmpty()) {
            SkinManager manager = mc.getSkinManager();

            for (PlayerInfo info : players) {
               if (info != null) {
                  GameProfile profile;
                  try {
                     profile = info.getProfile();
                  } catch (Throwable ignored) {
                     continue;
                  }

                  if (profile != null && profile.id() != null) {
                     UUID id = profile.id();
                     long last = lastFetchAt.getOrDefault(id, 0L);
                     if (now - last >= 60000L && !Boolean.TRUE.equals(inflight.putIfAbsent(id, Boolean.TRUE))) {
                        lastFetchAt.put(id, now);
                        GameProfile base = profile;
                        WORKERS.submit(() -> fetchAndApply(manager, id, base));
                     }
                  }
               }
            }
         }
      }
   }

   private static void fetchAndApply(SkinManager manager, UUID id, GameProfile base) {
      HttpURLConnection conn = null;

      try {
         String compact = id.toString().replace("-", "");
         conn = (HttpURLConnection)URI.create("https://sessionserver.mojang.com/session/minecraft/profile/" + compact + "?unsigned=false")
            .toURL()
            .openConnection();
         conn.setConnectTimeout(6000);
         conn.setReadTimeout(8000);
         conn.setRequestMethod("GET");
         conn.setInstanceFollowRedirects(true);
         if (conn.getResponseCode() != 200) {
            return;
         }

         String body;
         try (InputStream in = conn.getInputStream()) {
            body = new String(in.readAllBytes(), StandardCharsets.UTF_8);
         }

         if (body.isBlank()) {
            return;
         }

         JsonObject json = JsonParser.parseString(body).getAsJsonObject();
         String value = null;
         String sig = "";
         JsonArray props = json.has("properties") ? json.getAsJsonArray("properties") : null;
         if (props != null) {
            for (JsonElement el : props) {
               if (el.isJsonObject()) {
                  JsonObject p = el.getAsJsonObject();
                  if ("textures".equals(p.has("name") ? p.get("name").getAsString() : "")) {
                     value = p.has("value") ? p.get("value").getAsString() : null;
                     sig = p.has("signature") ? p.get("signature").getAsString() : "";
                     break;
                  }
               }
            }
         }

         if (value != null && !value.isBlank()) {
            GameProfile fresh = withTextures(base, value, sig);
            manager.get(fresh).thenAccept(opt -> opt.ifPresent(skin -> skins.put(id, skin)));
            return;
         }
      } catch (Throwable var20) {
         return;
      } finally {
         if (conn != null) {
            conn.disconnect();
         }

         inflight.remove(id);
      }
   }

   private static GameProfile withTextures(GameProfile base, String value, String sig) {
      try {
         PropertyMap map = new PropertyMap(HashMultimap.create());
         map.put("textures", new Property("textures", value, sig == null ? "" : sig));

         try {
            return GameProfile.class.getConstructor(UUID.class, String.class, PropertyMap.class).newInstance(base.id(), base.name(), map);
         } catch (NoSuchMethodException ignored) {
            GameProfile gp = GameProfile.class.getConstructor(UUID.class, String.class).newInstance(base.id(), base.name());

            PropertyMap existing;
            try {
               existing = (PropertyMap)GameProfile.class.getMethod("getProperties").invoke(gp);
            } catch (NoSuchMethodException e2) {
               existing = (PropertyMap)GameProfile.class.getMethod("properties").invoke(gp);
            }

            existing.put("textures", new Property("textures", value, sig == null ? "" : sig));
            return gp;
         }
      } catch (Throwable ignored) {
         return base;
      }
   }
}
