package com.xclienthud;

import java.util.ArrayList;
import java.util.HashMap;
import java.util.Iterator;
import java.util.List;
import java.util.Map;
import java.util.function.Predicate;
import net.fabricmc.loader.api.FabricLoader;
import net.minecraft.client.Minecraft;
import net.minecraft.client.multiplayer.ClientLevel;
import net.minecraft.client.player.LocalPlayer;
import net.minecraft.core.BlockPos;
import net.minecraft.world.InteractionHand;
import net.minecraft.world.effect.MobEffectInstance;
import net.minecraft.world.effect.MobEffects;
import net.minecraft.world.entity.Entity;
import net.minecraft.world.entity.ai.attributes.Attributes;
import net.minecraft.world.entity.boss.enderdragon.EndCrystal;
import net.minecraft.world.entity.player.Player;
import net.minecraft.world.item.Items;
import net.minecraft.world.level.Level;
import net.minecraft.world.level.block.Blocks;
import net.minecraft.world.level.block.RespawnAnchorBlock;
import net.minecraft.world.level.block.state.BlockState;
import net.minecraft.world.phys.BlockHitResult;
import net.minecraft.world.phys.EntityHitResult;
import net.minecraft.world.phys.HitResult;

/**
 * Crystal and Anchor Optimizer. Purely client-side: nothing extra is sent to the server, the server still
 * decides every real result, and anything it didn't actually do comes back on its own.
 *
 * <p>Crystal (works like Marlow's Crystal Optimizer 2.x): a crystal you break is hidden at once instead of
 * waiting a round trip for the server to remove it. While it's hidden, an attack aimed at it goes to the next
 * crystal behind it, and a right-click with crystals places on the obsidian/bedrock behind it, both in the
 * same tick. Nothing else sees through it, so swords, blocks and other items behave exactly like vanilla until
 * the server confirms. If the server never removes it (a cancelled hit), it reappears after 1.5 s.
 *
 * <p>Anchor (works like cutebow's Anchor Optimizer): a charged anchor you detonate is cleared at once, and for
 * a second a stale "still a charged anchor" update can't put it back. A new anchor placed there is never
 * blocked. If the server says the anchor really is still there once that second is up, it is restored.
 *
 * <p>No fast-place or miss-delay changes: those are what anticheats flag.
 */
public final class PvpOptimizer {
   public static final String CRYSTAL = "crystal_optimizer";
   public static final String ANCHOR = "anchor_optimizer";
   private static final long CRYSTAL_HIDE_MS = 1500L;
   private static final long ANCHOR_HOLD_MS = 1000L;
   /** Strength the server is about to end (it does so before telling the client) doesn't count. */
   private static final int STRENGTH_GRACE_TICKS = 30;

   private static Boolean marlowLoaded;

   private PvpOptimizer() {
   }

   // ------------------------------------------------------------------ crystals

   /** Entity id -> when it was hidden. Touched on the client thread only. */
   private static final Map<Integer, Long> HIDDEN = new HashMap<>();
   /** True while a crystal-only raycast / placement check should see past hidden crystals. */
   private static boolean seePast;
   private static HitResult savedAttackAim;
   private static HitResult savedUseAim;

   /** Marlow's Crystal Optimizer does the same thing; don't do it twice. */
   private static boolean crystalOn() {
      if (marlowLoaded == null) {
         marlowLoaded = FabricLoader.getInstance().isModLoaded("marlowcrystal");
      }

      return !marlowLoaded && ModMenuPrefs.on(CRYSTAL);
   }

   public static boolean isHidden(Entity e) {
      if (HIDDEN.isEmpty() || !(e instanceof EndCrystal)) {
         return false;
      }

      Long at = HIDDEN.get(e.getId());
      if (at == null) {
         return false;
      }

      if (e.isRemoved() || System.currentTimeMillis() - at > CRYSTAL_HIDE_MS) {
         HIDDEN.remove(e.getId());
         return false;
      }

      return true;
   }

   /** After vanilla's attack (packet sent, sprint slowdown applied): hide the crystal if this hit breaks it. */
   public static void afterAttack(Player player, Entity target) {
      if (!(target instanceof EndCrystal crystal) || !crystalOn() || !(player instanceof LocalPlayer local)) {
         return;
      }

      if (crystal.isRemoved() || crystal.isInvulnerable() || local.isSpectator()) {
         return;
      }

      // The server ignores hits on crystals outside the world border.
      if (!local.level().getWorldBorder().isWithinBounds(crystal.blockPosition())) {
         return;
      }

      if (!breaksCrystal(local)) {
         return;
      }

      HIDDEN.put(crystal.getId(), System.currentTimeMillis());
   }

   /** Any damage above zero breaks a crystal; attack damage already includes Weakness, Strength and the weapon. */
   private static boolean breaksCrystal(LocalPlayer player) {
      if (player.getAttributeValue(Attributes.ATTACK_DAMAGE) <= 0.0) {
         return false;
      }

      if (player.hasEffect(MobEffects.WEAKNESS)) {
         MobEffectInstance strength = player.getEffect(MobEffects.STRENGTH);
         if (strength != null && !strength.isInfiniteDuration() && strength.getDuration() <= STRENGTH_GRACE_TICKS) {
            return false;
         }
      }

      return true;
   }

   /** Level.getEntities: hide broken crystals, but only from a see-past raycast or crystal placement check. */
   public static Predicate<? super Entity> filter(Level level, Predicate<? super Entity> original) {
      if (!(level instanceof ClientLevel) || !seePast || HIDDEN.isEmpty()) {
         return original;
      }

      return e -> !isHidden(e) && (original == null || original.test(e));
   }

   /** ClientLevel.entitiesForRendering: don't draw hidden crystals. */
   public static Iterable<Entity> forRendering(Iterable<Entity> entities) {
      if (HIDDEN.isEmpty()) {
         return entities;
      }

      List<Entity> out = new ArrayList<>();
      for (Entity e : entities) {
         if (!isHidden(e)) {
            out.add(e);
         }
      }

      return out;
   }

   private static HitResult pickPast(Minecraft mc, LocalPlayer player) {
      Entity camera = mc.getCameraEntity() != null ? mc.getCameraEntity() : player;
      seePast = true;
      try {
         return player.raycastHitResult(1.0F, camera);
      } finally {
         seePast = false;
      }
   }

   private static boolean aimingAtHidden(Minecraft mc) {
      return mc.hitResult instanceof EntityHitResult ehr && isHidden(ehr.getEntity());
   }

   /** Minecraft.startAttack HEAD: aim at the next crystal behind one you already broke. */
   public static void attackStarted(Minecraft mc) {
      LocalPlayer player = mc.player;
      if (player == null || mc.level == null || player.isSpectator() || !crystalOn() || !aimingAtHidden(mc)) {
         return;
      }

      HitResult next = pickPast(mc, player);
      if (next instanceof EntityHitResult ehr && ehr.getEntity() instanceof EndCrystal) {
         savedAttackAim = mc.hitResult;
         mc.hitResult = next;
      }
   }

   public static void attackEnded(Minecraft mc) {
      if (savedAttackAim != null) {
         mc.hitResult = savedAttackAim;
         savedAttackAim = null;
      }
   }

   /** Minecraft.startUseItem HEAD: with crystals in hand, place on the base behind a crystal you already broke. */
   public static void useStarted(Minecraft mc) {
      LocalPlayer player = mc.player;
      if (player == null || mc.level == null || player.isSpectator() || !crystalOn() || !aimingAtHidden(mc)) {
         return;
      }

      // Only the hand holding crystals may see past it, so only re-aim when that's the hand used first.
      if (!player.getMainHandItem().is(Items.END_CRYSTAL)) {
         return;
      }

      HitResult behind = pickPast(mc, player);
      if (!(behind instanceof BlockHitResult bhr) || behind.getType() != HitResult.Type.BLOCK) {
         return;
      }

      BlockPos base = bhr.getBlockPos();
      BlockState state = mc.level.getBlockState(base);
      if ((state.is(Blocks.OBSIDIAN) || state.is(Blocks.BEDROCK)) && mc.level.isEmptyBlock(base.above())) {
         savedUseAim = mc.hitResult;
         mc.hitResult = bhr;
      }
   }

   public static void useEnded(Minecraft mc) {
      if (savedUseAim != null) {
         mc.hitResult = savedUseAim;
         savedUseAim = null;
      }
   }

   /** EndCrystalItem.useOn: its "is the spot free?" check skips crystals we already broke (client only). */
   public static void placementCheck(Level level, boolean start) {
      if (level != null && level.isClientSide()) {
         seePast = start && !HIDDEN.isEmpty() && crystalOn();
      }
   }

   // ------------------------------------------------------------------ anchors

   private record Held(BlockState before, long until) {
   }

   private static final Map<BlockPos, Held> CLEARED = new HashMap<>();
   /** The last real state the server sent for a held spot (applied when the hold ends). */
   private static final Map<BlockPos, BlockState> SERVER_SAID = new HashMap<>();
   private static boolean restoring;

   /** After a use-on-block packet is sent: clear a charged anchor this click detonates. */
   public static void afterUseOn(LocalPlayer player, InteractionHand hand, BlockHitResult hit) {
      if (!ModMenuPrefs.on(ANCHOR) || hit == null || player.isSpectator()) {
         return;
      }

      ClientLevel level = Minecraft.getInstance().level;
      if (level == null) {
         return;
      }

      BlockPos pos = hit.getBlockPos();
      BlockState state = level.getBlockState(pos);
      if (!state.is(Blocks.RESPAWN_ANCHOR)) {
         return;
      }

      int charge = state.getValue(RespawnAnchorBlock.CHARGE);
      if (charge <= 0 || level.dimension() == Level.NETHER) {
         return; // Empty anchors do nothing; in the Nether they set your spawn instead.
      }

      if (player.getItemInHand(hand).is(Items.GLOWSTONE) && charge < RespawnAnchorBlock.MAX_CHARGES) {
         return; // Charging, not detonating.
      }

      if (player.isSecondaryUseActive() && !player.getItemInHand(hand).isEmpty()) {
         return; // Sneaking with an item uses the item instead of the anchor.
      }

      BlockPos key = pos.immutable();
      CLEARED.put(key, new Held(state, System.currentTimeMillis() + ANCHOR_HOLD_MS));
      SERVER_SAID.remove(key);
      restoring = true;
      try {
         level.setBlock(key, Blocks.AIR.defaultBlockState(), 11);
      } finally {
         restoring = false;
      }
   }

   /**
    * ClientLevel.setBlock HEAD: while a detonated anchor is held cleared, refuse a stale charged anchor coming
    * back. Returns true to cancel. A new (empty) anchor, or anything else, always goes through.
    */
   public static boolean blockRestore(BlockPos pos, BlockState state) {
      if (CLEARED.isEmpty() || restoring) {
         return false;
      }

      Held held = CLEARED.get(pos);
      if (held == null) {
         return false;
      }

      if (System.currentTimeMillis() > held.until) {
         CLEARED.remove(pos);
         return false;
      }

      if (state.isAir()) {
         // The server agrees: the anchor is gone.
         CLEARED.remove(pos);
         SERVER_SAID.remove(pos);
         return false;
      }

      if (state.is(Blocks.RESPAWN_ANCHOR) && state.getValue(RespawnAnchorBlock.CHARGE) > 0) {
         SERVER_SAID.put(pos.immutable(), state);
         return true;
      }

      // Something else (a new anchor, a block you placed): the hold is over.
      CLEARED.remove(pos);
      SERVER_SAID.remove(pos);
      return false;
   }

   /** Every client tick: end holds whose time is up, restoring what the server really has there. */
   private static Object lastLevel;

   public static void tick(Minecraft mc) {
      if (mc.level != lastLevel) {
         lastLevel = mc.level;
         reset();
         if (mc.level != null) {
            XClientHudClient.LOGGER.info("[X Client] PvP optimizers active (crystal: {}, anchor: {})", crystalOn(), ModMenuPrefs.on(ANCHOR));
         }
         return;
      }

      if (CLEARED.isEmpty()) {
         return;
      }

      long now = System.currentTimeMillis();
      Iterator<Map.Entry<BlockPos, Held>> it = CLEARED.entrySet().iterator();
      while (it.hasNext()) {
         Map.Entry<BlockPos, Held> e = it.next();
         if (now <= e.getValue().until) {
            continue;
         }

         it.remove();
         BlockState real = SERVER_SAID.remove(e.getKey());
         if (real != null && mc.level != null) {
            // The blast didn't happen (spawn protection, a plugin): show the anchor again.
            restoring = true;
            try {
               mc.level.setBlock(e.getKey(), real, 11);
            } finally {
               restoring = false;
            }
         }
      }
   }

   /** New world/server: forget everything. */
   public static void reset() {
      HIDDEN.clear();
      CLEARED.clear();
      SERVER_SAID.clear();
      savedAttackAim = null;
      savedUseAim = null;
      seePast = false;
   }
}
