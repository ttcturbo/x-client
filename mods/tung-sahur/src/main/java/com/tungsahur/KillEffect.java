package com.tungsahur;

import com.mojang.blaze3d.vertex.PoseStack;
import com.tungsahur.render.CharacterModel;
import com.tungsahur.render.Glow;
import com.tungsahur.render.TungRenderer;
import java.util.Iterator;
import java.util.List;
import net.minecraft.client.Minecraft;
import net.minecraft.client.multiplayer.ClientLevel;
import net.minecraft.client.renderer.SubmitNodeCollector;
import net.minecraft.client.renderer.entity.EntityRenderDispatcher;
import net.minecraft.client.renderer.entity.state.AvatarRenderState;
import net.minecraft.client.renderer.entity.state.EntityRenderState;
import net.minecraft.client.renderer.entity.state.LivingEntityRenderState;
import net.minecraft.client.renderer.rendertype.RenderTypes;
import net.minecraft.client.renderer.texture.OverlayTexture;
import net.minecraft.sounds.SoundEvent;
import net.minecraft.sounds.SoundEvents;
import net.minecraft.sounds.SoundSource;
import net.minecraft.world.entity.Avatar;
import net.minecraft.world.entity.Entity;
import net.minecraft.world.entity.LivingEntity;
import net.minecraft.world.phys.Vec3;
import org.joml.Matrix4f;
import org.joml.Quaternionf;

/**
 * Tung Tung Sahur kill effect. When you kill a player (or a mob, if turned on), the body freezes standing while a
 * light pillar and fire rings rise around it; Tung Tung Tung Sahur appears behind it, drums "tung tung tung",
 * bonks it on the head with his bat, the body falls forward, and both slowly fade away.
 * Client-side only: it reacts to the health the server already sends and draws in the entity pass.
 */
public final class KillEffect {
   /** A kill counts as yours if you hit them this recently (Minecraft's own kill credit lasts 5 s; PvP finishes slower). */
   private static final long HIT_WINDOW_MS = 10000L;
   /** ...or if they die this soon after an explosion you set off (anchor, bed, end crystal) this close to it. */
   private static final long BLAST_WINDOW_MS = 4000L;
   private static final double BLAST_RADIUS = 12.0;
   private static final int FULL_BRIGHT = 0xF000F0;

   private static final float POP_AT = 2.0F;
   private static final float[] DRUMS = {2.05F, 2.22F, 2.39F};
   private static final float WIND_START = 2.55F;
   private static final float WIND_END = 3.0F;
   private static final float HIT_AT = 3.14F;
   private static final float FALL_END = 3.78F;
   private static final float FADE_START = 3.95F;
   private static final float FADE_END = 5.45F;
   private static final float TUNG_FADE_START = 4.15F;
   private static final float DURATION = 5.5F;
   /** Tung stands this far behind the victim. */
   private static final float BEHIND = 1.3F;

   /** Entity id -> when you last hit it. */
   private static final java.util.Map<Integer, Long> hits = new java.util.HashMap<>();
   /** Entity id -> when its effect started, so one death never plays twice. */
   private static final java.util.Map<Integer, Long> played = new java.util.HashMap<>();
   /** Entity id -> where a player you hit last stood (and when the server teleported them, if it did). */
   private static final java.util.Map<Integer, Spot> spots = new java.util.HashMap<>();
   /** Moving further than this in one tick is a teleport, not running. */
   private static final double TELEPORT_DISTANCE = 8.0;
   /** How long the spot from before a teleport is kept for the win message to arrive. */
   private static final long TELEPORT_HOLD_MS = 3000L;
   /** Win words between your name and theirs in a minigame's chat line. */
   private static final java.util.regex.Pattern WIN_WORDS = java.util.regex.Pattern.compile(
      "\\b(beat|killed|slain|slew|defeated|eliminated|knocked|destroyed|won against|finished|bested|outplayed|wrecked)\\b");
   private static Vec3 blast;
   private static long blastAt;
   private static Effect active;
   private static boolean broken;

   /** The corpse render state while it is being submitted, so the renderer mixin can fade it. */
   private static EntityRenderState corpseState;
   private static float corpseAlpha = 1.0F;

   private KillEffect() {
   }

   /** Need a frame to submit an entity render state with the current camera (version-specific types live in the mixin). */
   @FunctionalInterface
   public interface EntitySubmitter {
      void submit(EntityRenderState state, double x, double y, double z, PoseStack poseStack);
   }

   private static final class Spot {
      final Entity player;
      final String name;
      final double x;
      final double y;
      final double z;
      final float yaw;
      long jumpedAt = Long.MIN_VALUE / 2;

      Spot(Avatar player) {
         this.player = player;
         this.name = player.getName().getString().toLowerCase(java.util.Locale.ROOT);
         this.x = player.getX();
         this.y = player.getY();
         this.z = player.getZ();
         this.yaw = player.yBodyRot;
      }
   }

   private static final class Effect {
      final Entity victim;
      final ClientLevel level;
      final long startNanos = System.nanoTime();
      final double x;
      final double y;
      final double z;
      final float yaw;
      final float height;
      Float frozenBodyRot;
      float frozenYRot;
      float frozenXRot;
      float frozenAge;
      float frozenWalk;
      int sounds;

      Effect(Entity victim) {
         this(victim, victim.getX(), victim.getY(), victim.getZ(), victim instanceof LivingEntity l ? l.yBodyRot : victim.getYRot());
      }

      /** At a given spot: where a minigame loser stood before the server teleported them away. */
      Effect(Entity victim, double x, double y, double z, float yaw) {
         this.victim = victim;
         this.level = (ClientLevel)victim.level();
         this.x = x;
         this.y = y;
         this.z = z;
         this.yaw = yaw;
         this.height = Math.max(1.0F, victim.getBbHeight());
      }

      float age() {
         return (System.nanoTime() - this.startNanos) / 1.0E9F;
      }
   }

   // ---- triggering -----------------------------------------------------------------------------------------------

   /** You hit something: remember it (or, for an end crystal, the explosion it is about to make). */
   public static void onAttack(Entity target) {
      if (target instanceof net.minecraft.world.entity.boss.enderdragon.EndCrystal) {
         onBlast(target.position());
      } else if (target instanceof LivingEntity) {
         hits.put(target.getId(), System.currentTimeMillis());
      }
   }

   /** You set off (or may have set off) an explosion here: a respawn anchor or bed you used, a crystal you hit. */
   public static void onBlast(Vec3 at) {
      blast = at;
      blastAt = System.currentTimeMillis();
   }

   /** Minecraft says this entity just died (its death event, or its health hit 0). */
   public static void onDeath(LivingEntity victim) {
      Minecraft mc = Minecraft.getInstance();
      if (broken || !Config.get().killEffect || victim == mc.player || mc.level == null || victim.level() != mc.level
         || !(victim instanceof Avatar || Config.get().killEffectMobs)) {
         return;
      }

      long now = System.currentTimeMillis();
      Long started = played.get(victim.getId());
      if (started != null && now - started < 10000L) {
         return;
      }

      Long hit = hits.get(victim.getId());
      boolean byHit = hit != null && now - hit <= HIT_WINDOW_MS;
      boolean byBlast = blast != null && now - blastAt <= BLAST_WINDOW_MS && victim.position().distanceTo(blast) <= BLAST_RADIUS;
      if (byHit || byBlast) {
         hits.remove(victim.getId());
         played.put(victim.getId(), now);
         active = new Effect(victim);
         TungSahurClient.LOG.info("Kill effect for {} ({})", victim.getName().getString(), byHit ? "your hit" : "your explosion");
      }
   }

   public static void tick(Minecraft mc) {
      long now = System.currentTimeMillis();
      if (mc.level == null) {
         hits.clear();
         played.clear();
         return;
      }

      hits.values().removeIf(t -> now - t > HIT_WINDOW_MS);
      played.values().removeIf(t -> now - t > 10000L);
      spots.keySet().retainAll(hits.keySet());
      // Where each player you hit stands. A sudden jump is the server teleporting them (a lost minigame round):
      // keep the spot from before it for a moment, so a "you beat them" message can still play the effect there.
      for (Integer id : hits.keySet()) {
         if (!(mc.level.getEntity(id) instanceof Avatar player)) {
            continue;
         }

         Spot spot = spots.get(id);
         if (spot != null && now - spot.jumpedAt <= TELEPORT_HOLD_MS) {
            continue;
         }

         if (spot != null && player.position().distanceToSqr(spot.x, spot.y, spot.z) > TELEPORT_DISTANCE * TELEPORT_DISTANCE) {
            spot.jumpedAt = now;
            continue;
         }

         spots.put(id, new Spot(player));
      }
      // Backup for a death event that never came: anyone you hit who is now dead.
      for (Integer id : new java.util.ArrayList<>(hits.keySet())) {
         if (mc.level.getEntity(id) instanceof LivingEntity living && living.isDeadOrDying()) {
            onDeath(living);
         }
      }
   }

   /**
    * A chat line from the server. Minigames like Sumo end a round without a death and announce it instead
    * ("you beat them in the Sumo arena!"): if it names you, then a player you hit in the last few seconds, with a
    * win word between, that counts as your kill.
    */
   public static void onServerMessage(String text) {
      Minecraft mc = Minecraft.getInstance();
      if (broken || !Config.get().killEffect || mc.player == null || mc.level == null || hits.isEmpty()) {
         return;
      }

      String lower = text.toLowerCase(java.util.Locale.ROOT);
      int me = indexOfName(lower, mc.player.getName().getString().toLowerCase(java.util.Locale.ROOT));
      if (me < 0) {
         return;
      }

      long now = System.currentTimeMillis();
      for (Spot spot : spots.values()) {
         int them = indexOfName(lower, spot.name);
         if (them <= me || !WIN_WORDS.matcher(lower.substring(me, them)).find()) {
            continue;
         }

         Entity victim = spot.player;
         Long started = played.get(victim.getId());
         if (started != null && now - started < 10000L) {
            return;
         }

         hits.remove(victim.getId());
         played.put(victim.getId(), now);
         // a teleported loser plays where they were, otherwise where they are (the message can come in the same
         // tick as the teleport, before tick() has seen the jump)
         boolean jumped = now - spot.jumpedAt <= TELEPORT_HOLD_MS
            || victim.position().distanceToSqr(spot.x, spot.y, spot.z) > TELEPORT_DISTANCE * TELEPORT_DISTANCE;
         active = jumped ? new Effect(victim, spot.x, spot.y, spot.z, spot.yaw) : new Effect(victim);
         TungSahurClient.LOG.info("Kill effect for {} (you beat them)", spot.name);
         return;
      }
   }

   /** Where a whole name starts in a lower-case line, or -1 (so "Bob" never matches inside "Bobby"). */
   private static int indexOfName(String line, String name) {
      for (int i = line.indexOf(name); i >= 0; i = line.indexOf(name, i + 1)) {
         boolean before = i == 0 || !isNameChar(line.charAt(i - 1));
         int end = i + name.length();
         boolean after = end >= line.length() || !isNameChar(line.charAt(end));
         if (before && after) {
            return i;
         }
      }

      return -1;
   }

   private static boolean isNameChar(char c) {
      return c == '_' || Character.isLetterOrDigit(c);
   }

   /** Test hook: start the effect on an entity right away. */
   public static void startFor(Entity target) {
      active = new Effect(target);
   }

   public static boolean running() {
      return active != null;
   }

   // ---- renderer hooks -------------------------------------------------------------------------------------------

   /** Alpha the corpse is drawn with (1 for everything else). */
   public static float alphaFor(LivingEntityRenderState state) {
      return state == corpseState ? corpseAlpha : 1.0F;
   }

   public static boolean isCorpse(LivingEntityRenderState state) {
      return state == corpseState;
   }

   /** Called before entities are submitted: vanilla must not draw the victim, we draw it frozen ourselves. */
   public static void hideVictim(List<EntityRenderState> states) {
      Effect fx = active;
      if (fx == null || states.isEmpty()) {
         return;
      }

      int id = fx.victim.getId();
      Iterator<EntityRenderState> it = states.iterator();
      while (it.hasNext()) {
         EntityRenderState s = it.next();
         if (s instanceof AvatarRenderState a ? a.id == id
            : s.entityType == fx.victim.getType() && Math.abs(s.x - fx.victim.getX()) < 0.05 && Math.abs(s.z - fx.victim.getZ()) < 0.05
               && Math.abs(s.y - fx.victim.getY()) < 0.5) {
            it.remove();
         }
      }
   }

   /** Called after vanilla submitted the entities; the pose stack is camera-relative. */
   public static void submit(PoseStack poseStack, Vec3 cam, Quaternionf camRot, SubmitNodeCollector collector,
      EntityRenderDispatcher dispatcher, EntitySubmitter submitter) {
      Effect fx = active;
      if (fx == null) {
         return;
      }

      try {
         Minecraft mc = Minecraft.getInstance();
         float t = fx.age();
         if (t >= DURATION || mc.level != fx.level || !Config.get().killEffect) {
            active = null;
            return;
         }

         float rx = (float)(fx.x - cam.x);
         float ry = (float)(fx.y - cam.y);
         float rz = (float)(fx.z - cam.z);
         playSounds(fx, t);
         submitCorpse(fx, t, poseStack, collector, dispatcher, submitter, camRot, rx, ry, rz);
         submitGlow(fx, t, poseStack, collector, rx, ry, rz);
         if (t >= POP_AT) {
            submitTung(fx, t, poseStack, collector, rx, ry, rz);
         }
      } catch (Throwable e) {
         // Never take the game down over a cosmetic.
         TungSahurClient.LOG.error("Tung Tung Sahur kill effect stopped", e);
         broken = true;
         active = null;
      } finally {
         corpseState = null;
         corpseAlpha = 1.0F;
      }
   }

   // ---- the body: frozen standing, then falls forward and fades --------------------------------------------------

   private static void submitCorpse(Effect fx, float t, PoseStack poseStack, SubmitNodeCollector collector,
      EntityRenderDispatcher dispatcher, EntitySubmitter submitter, Quaternionf camRot, float rx, float ry, float rz) {
      float alpha = 1.0F - clamp01((t - FADE_START) / (FADE_END - FADE_START));
      if (alpha <= 0.01F) {
         return;
      }

      EntityRenderState state = dispatcher.extractEntity(fx.victim, Minecraft.getInstance().getDeltaTracker().getGameTimeDeltaPartialTick(false));
      boolean burning = t < HIT_AT;
      state.nameTag = null;
      state.displayFireAnimation = burning && t > 0.15F;
      state.shadowRadius = t < HIT_AT ? state.shadowRadius : 0.0F;
      if (t < HIT_AT + 0.3F) {
         state.lightCoords = FULL_BRIGHT;
      }

      if (state instanceof LivingEntityRenderState living) {
         // Freeze the pose it died in: standing, no death tilt, no walking or idle motion.
         if (fx.frozenBodyRot == null) {
            fx.frozenBodyRot = living.bodyRot;
            fx.frozenYRot = living.yRot;
            fx.frozenXRot = living.xRot;
            fx.frozenAge = living.ageInTicks;
            fx.frozenWalk = living.walkAnimationPos;
         }

         living.deathTime = 0.0F;
         living.bodyRot = fx.frozenBodyRot;
         living.yRot = fx.frozenYRot;
         living.xRot = fx.frozenXRot;
         living.ageInTicks = fx.frozenAge;
         living.walkAnimationPos = fx.frozenWalk;
         living.walkAnimationSpeed = 0.0F;
         living.hasRedOverlay = false;
      }

      // Falls forward from the feet after the bonk, with a little bounce at the end.
      float fall = 0.0F;
      if (t > HIT_AT) {
         float k = clamp01((t - HIT_AT) / (FALL_END - HIT_AT));
         fall = k * k * 90.0F;
         if (t > FALL_END) {
            float b = clamp01((t - FALL_END) / 0.18F);
            fall = 90.0F - (float)Math.sin(b * Math.PI) * 6.0F;
         }
      }

      float yaw = (float)Math.toRadians(-fx.yaw);
      poseStack.pushPose();
      poseStack.translate(rx, ry, rz);
      if (fall > 0.0F) {
         poseStack.mulPose(new Matrix4f().rotationY(yaw).rotateX((float)Math.toRadians(fall)).rotateY(-yaw));
      }

      corpseState = state;
      corpseAlpha = alpha;
      submitter.submit(state, 0.0, 0.0, 0.0, poseStack);
      corpseState = null;
      corpseAlpha = 1.0F;
      poseStack.popPose();
   }

   // ---- light pillar, fire rings, ground ring --------------------------------------------------------------------

   private static void submitGlow(Effect fx, float t, PoseStack poseStack, SubmitNodeCollector collector, float rx, float ry, float rz) {
      final float h = fx.height;
      final float pillarA = clamp01(t / 0.15F) * (1.0F - clamp01((t - 1.9F) / 0.6F));
      final float pillarH = 14.0F * easeOut(clamp01(t / 0.55F));
      final float ringA = clamp01((t - 0.1F) / 0.2F) * (1.0F - clamp01((t - 2.4F) / 0.4F));
      final float groundA = clamp01(t / 0.25F) * (1.0F - clamp01((t - FADE_START) / 1.2F));
      final float time = t;
      // A flash at head height when the bat lands.
      final float since = t - HIT_AT;
      final float hitK = since >= 0.0F && since < 0.4F ? since / 0.4F : -1.0F;
      poseStack.pushPose();
      poseStack.translate(rx, ry, rz);
      collector.submitCustomGeometry(poseStack, RenderTypes.lightning(), (pose, vc) -> {
         if (pillarA > 0.0F) {
            float pulse = 1.0F + 0.08F * (float)Math.sin(time * 18.0F);
            Glow.prism(vc, pose, 0.2F * pulse, 0.0F, pillarH, 0xFFFFF6D8, pillarA * 0.8F, 0.15F);
            Glow.prism(vc, pose, 0.4F * pulse, 0.0F, pillarH * 0.92F, 0xFFFFC24A, pillarA * 0.35F, 0.0F);
            Glow.prism(vc, pose, 0.7F * pulse, 0.0F, pillarH * 0.6F, 0xFFFF9A1F, pillarA * 0.12F, 0.0F);
         }

         if (ringA > 0.0F) {
            for (int i = 0; i < 3; i++) {
               float cycle = (time * 0.9F + i / 3.0F) % 1.0F;
               float y = cycle * (h + 0.4F) - 0.1F;
               float r = 0.95F - cycle * 0.3F;
               float a = ringA * (float)Math.sin(Math.PI * cycle);
               Glow.fireRing(vc, pose, r, y, 0.4F, time * 5.0F + i * 2.1F, a, 0.35F);
               Glow.fireRing(vc, pose, r * 1.04F, y, 0.25F, -time * 4.0F + i, a * 0.6F, 0.35F);
            }
         }

         if (groundA > 0.0F) {
            float grow = easeOut(clamp01(time / 0.4F));
            Glow.annulus(vc, pose, 1.35F * grow, 0.12F, 0.03F, 0xFFFFB436, groundA);
            Glow.annulus(vc, pose, 0.95F * grow, 0.05F, 0.035F, 0xFFFFE9B0, groundA * 0.8F);
            Glow.annulus(vc, pose, 0.7F * grow, 0.7F, 0.025F, 0xFFFF8A1A, groundA * 0.22F);
            Glow.embers(vc, pose, time, h, groundA);
         }

         if (hitK >= 0.0F) {
            Glow.annulus(vc, pose, 0.2F + hitK * 1.1F, 0.12F, h * 0.95F, 0xFFFFF0C0, (1.0F - hitK) * 0.9F);
            Glow.annulus(vc, pose, 0.3F + hitK * 1.6F, 0.14F, 0.05F, 0xFFFFA030, (1.0F - hitK) * 0.6F);
         }
      });
      poseStack.popPose();
   }

   // ---- Tung Tung Tung Sahur -------------------------------------------------------------------------------------

   private static void submitTung(Effect fx, float t, PoseStack poseStack, SubmitNodeCollector collector, float rx, float ry, float rz) {
      CharacterModel model = TungRenderer.tung();
      if (model == null) {
         return;
      }

      float pop = easeOutBack(clamp01((t - POP_AT) / 0.28F));
      float alpha = 1.0F - clamp01((t - TUNG_FADE_START) / (FADE_END - TUNG_FADE_START));
      if (pop <= 0.01F || alpha <= 0.01F) {
         return;
      }

      // Behind the victim, facing the same way, so the bat comes down on the back of its head.
      double yaw = Math.toRadians(fx.yaw);
      float fx0 = (float)-Math.sin(yaw);
      float fz0 = (float)Math.cos(yaw);
      CharacterModel.Pose p = new CharacterModel.Pose();
      p.armRX = armAngle(t);
      p.armRZ = -0.08F;
      p.armLX = 0.15F;
      p.armLZ = 0.12F;
      for (float d : DRUMS) {
         p.jaw = Math.max(p.jaw, 1.0F - Math.abs(t - d) / 0.09F);
      }

      if (t > HIT_AT && t < HIT_AT + 0.5F) {
         p.jaw = Math.max(p.jaw, 0.8F);
      }

      p.jaw = clamp01(p.jaw);
      float lean = 0.0F;
      float sinceHit = t - HIT_AT;
      if (sinceHit > -0.12F && sinceHit < 0.4F) {
         lean = sinceHit < 0.0F ? (sinceHit + 0.12F) / 0.12F : 1.0F - sinceHit / 0.4F;
      }

      poseStack.pushPose();
      poseStack.translate(rx - fx0 * BEHIND, ry, rz - fz0 * BEHIND);
      poseStack.mulPose(new Matrix4f().rotationY((float)Math.toRadians(-fx.yaw)).rotateX(lean * 0.25F));
      poseStack.scale(pop, pop, pop);
      TungRenderer.draw(model, p, poseStack, collector, FULL_BRIGHT, OverlayTexture.NO_OVERLAY, alpha);
      poseStack.popPose();
   }

   /** Right-arm angle (radians around the shoulder): hanging, wound up over the head, then a fast bonk. */
   private static float armAngle(float t) {
      float rest = 0.0F;
      float windup = (float)Math.toRadians(-205.0);
      float hit = (float)Math.toRadians(-102.0);
      float follow = (float)Math.toRadians(-70.0);
      if (t < WIND_START) {
         return rest;
      } else if (t < WIND_END) {
         return lerp(rest, windup, easeOut((t - WIND_START) / (WIND_END - WIND_START)));
      } else if (t < HIT_AT) {
         float k = (t - WIND_END) / (HIT_AT - WIND_END);
         return lerp(windup, hit, k * k);
      } else {
         return lerp(hit, follow, easeOut(clamp01((t - HIT_AT) / 0.45F)));
      }
   }

   private static void playSounds(Effect fx, float t) {
      cue(fx, t, 0, 0.0F, SoundEvents.FIRECHARGE_USE, 0.8F, 0.7F);
      cue(fx, t, 1, 0.05F, SoundEvents.BEACON_ACTIVATE, 0.9F, 1.6F);
      for (int i = 0; i < DRUMS.length; i++) {
         cue(fx, t, 2 + i, DRUMS[i], SoundEvents.NOTE_BLOCK_BASEDRUM.value(), 1.0F, i == 2 ? 0.6F : 0.75F);
      }

      cue(fx, t, 6, HIT_AT, SoundEvents.ZOMBIE_ATTACK_WOODEN_DOOR, 0.8F, 1.2F);
      cue(fx, t, 7, HIT_AT, SoundEvents.BAMBOO_WOOD_HIT, 1.0F, 0.6F);
      cue(fx, t, 8, FALL_END, SoundEvents.PLAYER_BIG_FALL, 1.0F, 0.9F);
   }

   private static void cue(Effect fx, float t, int bit, float at, SoundEvent sound, float volume, float pitch) {
      if (t >= at && (fx.sounds & 1 << bit) == 0) {
         fx.sounds |= 1 << bit;
         if (t - at < 0.3F) {
            fx.level.playLocalSound(fx.x, fx.y + 1.0, fx.z, sound, SoundSource.PLAYERS, volume, pitch, false);
         }
      }
   }

   // ---- small math helpers ---------------------------------------------------------------------------------------

   private static float clamp01(float v) {
      return v < 0.0F ? 0.0F : Math.min(v, 1.0F);
   }

   private static float lerp(float a, float b, float k) {
      return a + (b - a) * k;
   }

   private static float easeOut(float k) {
      float inv = 1.0F - k;
      return 1.0F - inv * inv * inv;
   }

   private static float easeOutBack(float k) {
      float c1 = 1.9F;
      float c3 = c1 + 1.0F;
      float m = k - 1.0F;
      return 1.0F + c3 * m * m * m + c1 * m * m;
   }
}
