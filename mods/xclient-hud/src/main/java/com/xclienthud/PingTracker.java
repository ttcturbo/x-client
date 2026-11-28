package com.xclienthud;

import net.minecraft.client.Minecraft;
import net.minecraft.client.multiplayer.ClientPacketListener;
import net.minecraft.client.multiplayer.PlayerInfo;
import net.minecraft.client.player.LocalPlayer;
import net.minecraft.network.Connection;
import net.minecraft.network.protocol.ping.ServerboundPingRequestPacket;
import net.minecraft.util.Util;

/**
 * Real round-trip ping. Every two seconds we send the server a ping request (the same packet
 * F3's ping chart uses) and time the pong. The tab-list latency the HUD used before is set by
 * the server, refreshed only every ~30s, averaged, and faked by many proxies, so it is only a
 * fallback for servers that never answer.
 */
public final class PingTracker {
   private static final long SEND_EVERY_MS = 2000L;
   /** No pong for this long → the server doesn't answer pings; use the tab-list number. */
   private static final long STALE_MS = 7000L;

   private static long lastSentAt;
   private static long lastPongTime = Long.MIN_VALUE;
   private static long lastPongAt;
   private static double smoothed = -1.0;
   private static int latest = -1;
   private static ClientPacketListener lastConn;

   private PingTracker() {
   }

   /** Called every client tick: sends the next ping request while on a remote server. */
   public static void tick(Minecraft mc) {
      ClientPacketListener conn = mc == null ? null : mc.getConnection();
      if (conn != lastConn) {
         lastConn = conn;
         reset();
      }

      if (conn == null || mc.player == null || !isRemoteMultiplayer(mc)) {
         return;
      }

      long now = Util.getMillis();
      if (now - lastSentAt >= SEND_EVERY_MS) {
         lastSentAt = now;
         try {
            conn.send(new ServerboundPingRequestPacket(now));
         } catch (Throwable ignored) {
         }
      }
   }

   /** The server's pong; {@code sentAt} is the Util.getMillis() value we (or F3) sent. */
   public static void onPong(long sentAt) {
      if (sentAt == lastPongTime) {
         return; // the listener sees each packet on the network thread and again on the main thread
      }

      lastPongTime = sentAt;
      long rtt = Util.getMillis() - sentAt;
      if (rtt < 0L || rtt > 60000L) {
         return;
      }

      latest = (int)rtt;
      lastPongAt = Util.getMillis();
      // Light smoothing so one hiccup doesn't make the number jump around.
      smoothed = smoothed < 0.0 ? rtt : smoothed * 0.6 + rtt * 0.4;
   }

   private static void reset() {
      lastSentAt = 0L;
      lastPongTime = Long.MIN_VALUE;
      lastPongAt = 0L;
      smoothed = -1.0;
      latest = -1;
   }

   /** Current ping in ms, or null in singleplayer / before the first reading. */
   public static Integer pingMs(Minecraft mc) {
      if (mc == null || mc.player == null || mc.getConnection() == null || !isRemoteMultiplayer(mc)) {
         return null;
      }

      if (smoothed >= 0.0 && Util.getMillis() - lastPongAt < STALE_MS) {
         return (int)Math.round(smoothed);
      }

      PlayerInfo info = resolveLocalInfo(mc.getConnection(), mc.player);
      if (info != null && info.getLatency() > 0) {
         return info.getLatency();
      }

      return latest >= 0 ? latest : null;
   }

   public static String format(Minecraft mc) {
      Integer ms = pingMs(mc);
      return ms == null ? "-" : ms + " ms";
   }

   /** Kept for callers that refreshed before formatting; sampling now happens in tick(). */
   public static void refresh(Minecraft mc) {
   }

   private static PlayerInfo resolveLocalInfo(ClientPacketListener conn, LocalPlayer player) {
      PlayerInfo info = conn.getPlayerInfo(player.getUUID());
      if (info != null) {
         return info;
      }

      try {
         String name = player.getGameProfile().name();
         if (name != null && !name.isBlank()) {
            info = conn.getPlayerInfo(name);
            if (info != null) {
               return info;
            }

            return conn.getPlayerInfoIgnoreCase(name);
         }
      } catch (Throwable ignored) {
      }

      return null;
   }

   private static boolean isRemoteMultiplayer(Minecraft mc) {
      if (mc != null && mc.getConnection() != null) {
         try {
            Connection connection = mc.getConnection().getConnection();
            if (connection != null && connection.isMemoryConnection()) {
               return false;
            }
         } catch (Throwable ignored) {
         }

         return !mc.hasSingleplayerServer();
      }

      return false;
   }
}
