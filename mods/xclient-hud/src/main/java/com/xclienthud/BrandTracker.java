package com.xclienthud;

import java.net.URI;
import java.net.http.HttpClient;
import java.net.http.HttpRequest;
import java.net.http.HttpResponse.BodyHandlers;
import java.time.Duration;
import java.util.Collections;
import java.util.HashSet;
import java.util.Set;
import java.util.UUID;
import java.util.concurrent.ConcurrentHashMap;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;
import java.util.regex.Matcher;
import java.util.regex.Pattern;
import net.minecraft.client.Minecraft;
import net.minecraft.client.multiplayer.ClientPacketListener;
import net.minecraft.client.multiplayer.PlayerInfo;
import net.minecraft.client.multiplayer.ServerData;
import net.minecraft.network.protocol.common.ServerboundCustomPayloadPacket;
import net.minecraft.network.protocol.common.custom.CustomPacketPayload;

public final class BrandTracker {
   /** Batch lookup on exorcism.site: POST {"uuids":[...]} → {"online":[...]}. */
   private static final String CHECK_URL = "https://exorcism.site/xclient/presence/check";
   private static final long ANNOUNCE_MS = 15000L;
   private static final long PRESENCE_POLL_MS = 20000L;
   /** A player who isn't on X Client is asked about again at most once a minute. */
   private static final long PRESENCE_RETRY_MS = 60000L;
   private static final Set<UUID> PEERS = Collections.synchronizedSet(new HashSet<>());
   private static final ConcurrentHashMap<UUID, Long> CHECKED_AT = new ConcurrentHashMap<>();
   private static final Set<UUID> IN_FLIGHT = ConcurrentHashMap.newKeySet();
   private static boolean announced;
   private static long lastAnnounceAt;
   private static long lastPresencePollAt;
   private static HttpClient http;
   private static ExecutorService httpExec;

   private BrandTracker() {
   }

   public static void mark(UUID uuid) {
      if (uuid != null) {
         PEERS.add(uuid);
      }
   }

   public static boolean isXClient(UUID uuid) {
      if (uuid == null) {
         return false;
      }

      Minecraft mc = Minecraft.getInstance();
      return mc.player != null && uuid.equals(mc.player.getUUID()) ? true : PEERS.contains(uuid);
   }

   public static void tick(Minecraft mc) {
      if (mc.player != null && mc.getConnection() != null) {
         mark(mc.player.getUUID());
         long now = System.currentTimeMillis();
         if (shouldSendBrand(mc) && (!announced || now - lastAnnounceAt > 15000L)) {
            announce(mc);
            announced = true;
            lastAnnounceAt = now;
         }

         if (lastPresencePollAt == 0L || now - lastPresencePollAt > PRESENCE_POLL_MS) {
            lastPresencePollAt = now;
            pollPresence(mc.getConnection(), now);
         }
      } else {
         announced = false;
         lastPresencePollAt = 0L;
         PEERS.clear();
         CHECKED_AT.clear();
         IN_FLIGHT.clear();
      }
   }

   public static void onBrandPayload(UUID uuid) {
      mark(uuid);
   }

   private static boolean shouldSendBrand(Minecraft mc) {
      if (mc.hasSingleplayerServer()) {
         return true;
      }

      ServerData data = mc.getCurrentServer();
      return data != null && data.isLan();
   }

   private static void announce(Minecraft mc) {
      try {
         UUID id = mc.player.getUUID();
         CustomPacketPayload payload = new XClientBrandPayload(id);
         mc.getConnection().send(new ServerboundCustomPayloadPacket(payload));
      } catch (Throwable var3) {
      }
   }

   private static void pollPresence(ClientPacketListener connection, long now) {
      StringBuilder body = new StringBuilder("{\"uuids\":[");
      int n = 0;
      for (PlayerInfo info : connection.getListedOnlinePlayers()) {
         UUID id = info.getProfile().id();
         if (id == null || PEERS.contains(id) || n >= 256) {
            continue;
         }

         Long last = CHECKED_AT.get(id);
         if (last == null || now - last >= PRESENCE_RETRY_MS) {
            CHECKED_AT.put(id, now);
            body.append(n++ == 0 ? "" : ",").append('"').append(id).append('"');
         }
      }

      if (n > 0) {
         fetchPresence(body.append("]}").toString());
      }
   }

   private static synchronized HttpClient http() {
      if (http == null) {
         httpExec = Executors.newSingleThreadExecutor(r -> {
            Thread t = new Thread(r, "xclient-brand");
            t.setDaemon(true);
            return t;
         });
         http = HttpClient.newBuilder().connectTimeout(Duration.ofSeconds(4L)).executor(httpExec).build();
      }

      return http;
   }

   private static void fetchPresence(String json) {
      HttpRequest req = HttpRequest.newBuilder(URI.create(CHECK_URL))
         .timeout(Duration.ofSeconds(8L))
         .header("Content-Type", "application/json")
         .POST(HttpRequest.BodyPublishers.ofString(json))
         .build();
      http().sendAsync(req, BodyHandlers.ofString()).whenComplete((res, err) -> {
         if (err != null || res == null || res.statusCode() != 200) {
            return;
         }

         Matcher m = UUID_HEX.matcher(res.body());
         while (m.find()) {
            String h = m.group(1);
            try {
               mark(UUID.fromString(h.substring(0, 8) + "-" + h.substring(8, 12) + "-" + h.substring(12, 16) + "-" + h.substring(16, 20) + "-" + h.substring(20)));
            } catch (IllegalArgumentException ignored) {
            }
         }
      });
   }

   private static final Pattern UUID_HEX = Pattern.compile("\"([0-9a-f]{32})\"");
}
