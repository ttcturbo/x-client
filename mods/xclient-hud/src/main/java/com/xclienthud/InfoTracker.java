package com.xclienthud;

import java.util.Locale;
import net.minecraft.client.Minecraft;
import net.minecraft.client.multiplayer.ServerData;
import net.minecraft.client.player.LocalPlayer;
import net.minecraft.world.entity.Entity;
import net.minecraft.world.entity.LivingEntity;
import net.minecraft.world.entity.player.Player;
import net.minecraft.world.phys.AABB;
import net.minecraft.world.phys.EntityHitResult;
import net.minecraft.world.phys.Vec3;

/** Numbers for the Lunar-style info mods: reach, combo, speed, server and day. */
public final class InfoTracker {
   /** Combo ends this long after your last hit, like Lunar's. */
   private static final long COMBO_TIMEOUT_MS = 2000L;
   /** Reach readout clears after this, so an old hit isn't shown as current. */
   private static final long REACH_SHOWN_MS = 5000L;

   private static double lastReach = -1.0;
   private static long lastReachAt;
   private static long lastHitAt;
   /** True while reading the real world clock, past the Always Day / Night override. */
   private static boolean realClock;
   private static int combo;
   private static int lastHurtTime;
   private static Vec3 lastPos;
   private static double speed;

   private InfoTracker() {
   }

   /** Called when the local player swings at an entity (MultiPlayerGameMode.attack). */
   public static void onAttack(Player attacker, Entity target) {
      Minecraft mc = Minecraft.getInstance();
      if (mc == null || attacker != mc.player || target == null) {
         return;
      }

      long now = System.currentTimeMillis();
      ExtraHud.onAttack(target);
      lastReach = reachTo(mc, attacker, target);
      lastReachAt = now;

      // Hits into invulnerability frames deal nothing, so they don't extend a combo.
      if (target instanceof LivingEntity living && living.hurtTime > 0) {
         return;
      }

      combo = now - lastHitAt <= COMBO_TIMEOUT_MS ? combo + 1 : 1;
      lastHitAt = now;
   }

   /** Spears go through piercingAttack, which never calls attack(). */
   public static void onPiercingAttack() {
      Minecraft mc = Minecraft.getInstance();
      if (mc != null && mc.player != null && mc.hitResult instanceof EntityHitResult hit) {
         onAttack(mc.player, hit.getEntity());
      }
   }

   /** Where the crosshair ray hit the target, or the box's nearest point if it wasn't that ray. */
   private static double reachTo(Minecraft mc, Player attacker, Entity target) {
      Vec3 eye = attacker.getEyePosition();
      if (mc.hitResult instanceof EntityHitResult hit && hit.getEntity() == target) {
         return eye.distanceTo(hit.getLocation());
      }

      AABB box = target.getBoundingBox();
      double cx = Math.max(box.minX, Math.min(eye.x, box.maxX));
      double cy = Math.max(box.minY, Math.min(eye.y, box.maxY));
      double cz = Math.max(box.minZ, Math.min(eye.z, box.maxZ));
      return eye.distanceTo(new Vec3(cx, cy, cz));
   }

   public static void tick(Minecraft mc) {
      LocalPlayer player = mc == null ? null : mc.player;
      if (player == null) {
         lastPos = null;
         speed = 0.0;
         combo = 0;
         return;
      }

      // Getting hit ends your combo.
      if (player.hurtTime > 0 && lastHurtTime == 0) {
         combo = 0;
      }

      lastHurtTime = player.hurtTime;
      if (System.currentTimeMillis() - lastHitAt > COMBO_TIMEOUT_MS) {
         combo = 0;
      }

      Vec3 pos = player.position();
      if (lastPos != null) {
         double dx = pos.x - lastPos.x;
         double dz = pos.z - lastPos.z;
         double bps = Math.sqrt(dx * dx + dz * dz) * 20.0;
         // Teleports and respawns would read as huge speeds; ignore those ticks.
         if (bps < 200.0) {
            speed = speed * 0.6 + bps * 0.4;
         }
      }

      lastPos = pos;
   }

   public static String reachText() {
      if (lastReach < 0.0 || System.currentTimeMillis() - lastReachAt > REACH_SHOWN_MS) {
         return "No hit";
      }

      return String.format(Locale.ROOT, "%.2f blocks", lastReach);
   }

   public static String comboText() {
      return combo <= 0 ? "No combo" : combo + (combo == 1 ? " hit" : " hits");
   }

   public static String speedText() {
      return String.format(Locale.ROOT, "%.2f b/s", speed < 0.01 ? 0.0 : speed);
   }

   public static String serverText(Minecraft mc) {
      if (mc.isLocalServer()) {
         return "Singleplayer";
      }

      ServerData data = mc.getCurrentServer();
      return data == null || data.ip == null || data.ip.isBlank() ? "Offline" : data.ip.replaceFirst(":25565$", "");
   }

   public static String dayText(Minecraft mc) {
      if (mc.level == null) {
         return "-";
      }

      realClock = true;
      try {
         return "Day " + (mc.level.getOverworldClockTime() / 24000L + 1L);
      } finally {
         realClock = false;
      }
   }

   /** Always Day / Night fake the sky; the Day Counter still has to count real days. */
   public static boolean readingRealClock() {
      return realClock;
   }
}
