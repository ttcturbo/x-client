package com.xclienthud;

import java.util.ArrayList;
import java.util.Collection;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Locale;
import java.util.Map;
import net.minecraft.client.Minecraft;
import net.minecraft.client.gui.Font;
import net.minecraft.client.gui.GuiGraphicsExtractor;
import net.minecraft.client.player.LocalPlayer;
import net.minecraft.core.component.DataComponents;
import net.minecraft.server.packs.repository.Pack;
import net.minecraft.world.entity.Entity;
import net.minecraft.world.entity.LivingEntity;
import net.minecraft.world.entity.player.Inventory;
import net.minecraft.world.entity.player.Player;
import net.minecraft.world.entity.projectile.throwableitemprojectile.ThrownEnderpearl;
import net.minecraft.world.food.FoodProperties;
import net.minecraft.world.item.Item;
import net.minecraft.world.item.ItemStack;
import net.minecraft.world.item.Items;
import net.minecraft.world.level.ClipContext;
import net.minecraft.world.phys.BlockHitResult;
import net.minecraft.world.phys.HitResult;
import net.minecraft.world.phys.Vec3;
import org.joml.Matrix3x2fStack;

/**
 * The PvP HUDs players ask for most: Item Counter, Cooldowns, Target HUD, Totem Pops, Pearl
 * Timer, Pack Display and Food. Each is a normal HudPanel, so it can be toggled in the Right
 * Shift menu, dragged in Edit HUD and scaled / faded like the others.
 */
public final class ExtraHud {
   private static final int PAD = 6;
   private static final int ICON = 16;
   private static final int ROW_H = 18;
   private static final int WHITE = 0xFFF4F4F7;
   private static final int MUTE = 0xFFA0A0AC;
   private static final int RED = 0xFFFF5A5A;
   private static final int YELLOW = 0xFFFFD45A;
   private static final int GREEN = 0xFF5CE07A;
   private static final int TRACK = 0x70000000;
   private static final long TARGET_SHOWN_MS = 6000L;

   private ExtraHud() {
   }

   // ------------------------------------------------------------------ item counter

   private record Counted(Item item, String label, int low) {
   }

   private static final Counted[] COUNTED = new Counted[]{
      new Counted(Items.TOTEM_OF_UNDYING, "Totems", 1),
      new Counted(Items.GOLDEN_APPLE, "Gapples", 2),
      new Counted(Items.ENCHANTED_GOLDEN_APPLE, "God apples", 0),
      new Counted(Items.ENDER_PEARL, "Pearls", 2),
      new Counted(Items.END_CRYSTAL, "Crystals", 8),
      new Counted(Items.OBSIDIAN, "Obsidian", 8),
      new Counted(Items.EXPERIENCE_BOTTLE, "XP", 8),
      new Counted(Items.SPLASH_POTION, "Splash pots", 1),
      new Counted(Items.ARROW, "Arrows", 8),
      new Counted(Items.WIND_CHARGE, "Wind charges", 2)
   };

   private record Row(ItemStack icon, String text, int color, float bar) {
   }

   private static List<Row> itemRows(LocalPlayer player) {
      List<Row> rows = new ArrayList<>();
      if (player == null) {
         return rows;
      }

      Inventory inv = player.getInventory();
      Map<Item, Integer> counts = new LinkedHashMap<>();
      for (int i = 0; i < inv.getContainerSize(); i++) {
         ItemStack s = inv.getItem(i);
         if (!s.isEmpty()) {
            Item item = s.getItem();
            // Every arrow type counts as arrows.
            if (item == Items.SPECTRAL_ARROW || item == Items.TIPPED_ARROW) {
               item = Items.ARROW;
            }

            counts.merge(item, s.getCount(), Integer::sum);
         }
      }

      for (Counted c : COUNTED) {
         int n = counts.getOrDefault(c.item, 0);
         boolean keepAtZero = HudOptions.on("items", "zero")
            && (c.item == Items.TOTEM_OF_UNDYING || c.item == Items.GOLDEN_APPLE || c.item == Items.ENDER_PEARL);
         if (n > 0 || keepAtZero) {
            rows.add(new Row(new ItemStack(c.item), Integer.toString(n), n <= c.low && HudOptions.on("items", "low") ? RED : WHITE, -1.0F));
         }
      }

      return rows;
   }

   // ------------------------------------------------------------------ cooldowns

   private static final Item[] COOLDOWN_ITEMS = new Item[]{
      Items.ENDER_PEARL, Items.SHIELD, Items.CHORUS_FRUIT, Items.WIND_CHARGE, Items.GOAT_HORN, Items.MACE, Items.TRIDENT
   };
   /** First time / fraction we saw each cooldown, to estimate seconds left on any server. */
   private static final Map<Item, double[]> COOLDOWN_SEEN = new LinkedHashMap<>();

   private static List<Row> cooldownRows(LocalPlayer player) {
      List<Row> rows = new ArrayList<>();
      if (player == null) {
         return rows;
      }

      long now = System.currentTimeMillis();
      for (Item item : COOLDOWN_ITEMS) {
         ItemStack stack = new ItemStack(item);
         float left = player.getCooldowns().getCooldownPercent(stack, 0.0F);
         if (left <= 0.0F) {
            COOLDOWN_SEEN.remove(item);
            continue;
         }

         double[] seen = COOLDOWN_SEEN.get(item);
         if (seen == null || left > seen[1] + 0.05) {
            seen = new double[]{now, left};
            COOLDOWN_SEEN.put(item, seen);
         }

         double elapsed = (now - seen[0]) / 1000.0;
         double used = seen[1] - left;
         String text;
         if (elapsed > 0.15 && used > 0.0) {
            text = String.format(Locale.ROOT, "%.1fs", left * elapsed / used);
         } else {
            text = Math.round(left * 100.0F) + "%";
         }

         rows.add(new Row(stack, text, left < 0.15F ? GREEN : WHITE, HudOptions.on("cooldowns", "bar") ? left : -1.0F));
      }

      return rows;
   }

   // ------------------------------------------------------------------ target

   private static LivingEntity target;
   private static long targetAt;

   /** Called from InfoTracker when you hit something. */
   public static void onAttack(Entity hit) {
      if (hit instanceof LivingEntity living) {
         target = living;
         targetAt = System.currentTimeMillis();
      }
   }

   private static LivingEntity liveTarget(Minecraft mc) {
      if (target == null || mc.level == null || mc.player == null) {
         return null;
      }

      if (target.isRemoved() || !target.isAlive() || target.level() != mc.level
         || System.currentTimeMillis() - targetAt > TARGET_SHOWN_MS || target.distanceTo(mc.player) > 32.0F) {
         target = null;
         return null;
      }

      return target;
   }

   // ------------------------------------------------------------------ totem pops

   private static final Map<String, int[]> POPS = new LinkedHashMap<>();
   private static Object popsLevel;

   /** Entity events from the server: 35 = totem used, 3 = death. */
   public static void onEntityEvent(Entity entity, byte event) {
      if (!(entity instanceof Player p)) {
         return;
      }

      String name = p.getGameProfile().name();
      if (event == 35) {
         int[] v = POPS.remove(name);
         v = v == null ? new int[]{0} : v;
         v[0]++;
         POPS.put(name, v); // most recent last
         Minecraft mc = Minecraft.getInstance();
         boolean self = mc.player != null && name.equals(mc.player.getGameProfile().name());
         if (!self || HudOptions.on("totem_pops", "self")) {
            alertName = name;
            alertSelf = self;
            alertCount = v[0];
            alertAt = System.currentTimeMillis();
         }
      } else if (event == 3) {
         POPS.remove(name);
      }
   }

   private static List<String[]> popRows(Minecraft mc) {
      if (mc.level != popsLevel) {
         popsLevel = mc.level;
         POPS.clear();
      }

      List<String[]> rows = new ArrayList<>();
      List<String> names = new ArrayList<>(POPS.keySet());
      for (int i = names.size() - 1; i >= 0 && rows.size() < 6; i--) {
         String n = names.get(i);
         boolean self = mc.player != null && n.equals(mc.player.getGameProfile().name());
         if (self && !HudOptions.on("totem_pops", "self")) {
            continue;
         }

         rows.add(new String[]{popName(n, self), Integer.toString(POPS.get(n)[0]), self ? "1" : "0"});
      }

      return rows;
   }

   private static String alertName;
   private static boolean alertSelf;
   private static int alertCount;
   private static long alertAt;
   private static final long ALERT_MS = 2600L;

   /** What a row or alert calls a player, per the Totem Pops settings. */
   private static String popName(String username, boolean self) {
      if (self) {
         return "username".equals(HudOptions.style("totem_pops", "self_name")) ? username : "You";
      }

      return "opponent".equals(HudOptions.style("totem_pops", "opp_name")) ? "Opponent" : username;
   }

   private static int nameColor(boolean self) {
      return HudOptions.colorOf("totem_pops", self ? "self_color" : "opp_color");
   }

   private static int countColor(int n) {
      return switch (HudOptions.style("totem_pops", "count_color")) {
         case "accent" -> HudChrome.accentBright(1.0F);
         case "white" -> WHITE;
         default -> n >= 3 ? RED : n == 2 ? YELLOW : GREEN;
      };
   }

   /** Short "Name popped #2" toast with a totem, top-center, fading out. */
   private static void drawPopAlert(GuiGraphicsExtractor g, Font font, int gw, int gh) {
      if (alertName == null) {
         return;
      }

      long age = System.currentTimeMillis() - alertAt;
      if (age >= ALERT_MS) {
         alertName = null;
         return;
      }

      float in = Math.min(1.0F, age / 140.0F);
      float out = Math.min(1.0F, (ALERT_MS - age) / 400.0F);
      float a = Math.min(in, out);
      String name = popName(alertName, alertSelf);
      String rest = " popped";
      String count = alertCount > 1 ? "  #" + alertCount : "";
      int textW = font.width(name) + font.width(rest) + font.width(count);
      int w = 6 + 16 + 5 + textW + 8;
      int h = 22;
      int x = (gw - w) / 2;
      int y = gh / 5 - Math.round((1.0F - in) * 6.0F);
      HudChrome.panel(g, x, y, w, h, HudChrome.withAlpha(0x08080E, 0.78F * a),
         HudChrome.applyAlpha(HudChrome.accentBorder(0.4F), a));
      if (a > 0.5F) {
         g.item(new ItemStack(Items.TOTEM_OF_UNDYING), x + 5, y + 3);
      }
      int tx = x + 6 + 16 + 5;
      int ty = y + 7;
      HudChrome.hudText(g, font, name, tx, ty, HudChrome.applyAlpha(nameColor(alertSelf), a), true);
      tx += font.width(name);
      HudChrome.hudText(g, font, rest, tx, ty, HudChrome.applyAlpha(MUTE, a), true);
      tx += font.width(rest);
      if (!count.isEmpty()) {
         HudChrome.hudText(g, font, count, tx, ty, HudChrome.applyAlpha(countColor(alertCount), a), true);
      }
   }

   // ------------------------------------------------------------------ pearl timer

   /** "Lands in 2.3s", or just "2.3s" when the title is hidden. */
   private static String pearlText(double s) {
      return HudOptions.showTitle("pearl_timer")
         ? String.format(Locale.ROOT, "Lands in %.1fs", s)
         : String.format(Locale.ROOT, "%.1fs", s);
   }

   /**
    * Your pearls in flight: entity id -> game tick it should land. The server stops sending a
    * pearl once it flies out of tracking range (about 64 blocks), so the client entity vanishes
    * mid-air. The last prediction keeps counting down instead of the timer disappearing.
    */
   private static final java.util.Map<Integer, long[]> PEARLS = new java.util.HashMap<>();
   private static Vec3 lastPlayerPos;
   private static final java.util.Set<Integer> SEEN = new java.util.HashSet<>();
   private static Object lastLevel;

   /** Seconds until your nearest-landing pearl lands, or -1 with none in the air. */
   private static double pearlSeconds(Minecraft mc) {
      if (mc.level == null || mc.player == null) {
         PEARLS.clear();
         return -1.0;
      }

      long now = mc.level.getGameTime();
      // Work once per game tick (20/s), not once per frame: the HUD draws hundreds of times a
      // second and the flight simulation below is up to 600 block raycasts per pearl.
      if (now == lastPearlTick && lastLevel == mc.level) {
         return cachedPearl;
      }

      lastPearlTick = now;
      cachedPearl = pearlSecondsTick(mc, now);
      return cachedPearl;
   }

   private static long lastPearlTick = Long.MIN_VALUE;
   private static double cachedPearl = -1.0;

   private static double pearlSecondsTick(Minecraft mc, long now) {
      Vec3 me = mc.player.position();
      // New world, or you teleported (a pearl landed): what was in flight is done.
      if (lastLevel != mc.level || (lastPlayerPos != null && lastPlayerPos.distanceToSqr(me) > 64.0)) {
         PEARLS.clear();
      }

      lastLevel = mc.level;
      lastPlayerPos = me;
      SEEN.clear();
      for (Entity e : mc.level.entitiesForRendering()) {
         if (e instanceof ThrownEnderpearl pearl && pearl.getOwner() == mc.player) {
            SEEN.add(pearl.getId());
            // {land tick, last distance to you squared, tick it was last simulated}
            long[] v = PEARLS.get(pearl.getId());
            long dist = (long)pearl.distanceToSqr(mc.player);
            if (v == null || now - v[2] >= 5L) {
               // New pearl, or refresh the prediction every quarter second (server corrections).
               PEARLS.put(pearl.getId(), new long[]{now + ticksToLand(mc, pearl), dist, now});
            } else {
               v[1] = dist;
            }
         }
      }

      java.util.Set<Integer> seen = SEEN;

      double best = Double.MAX_VALUE;
      java.util.Iterator<java.util.Map.Entry<Integer, long[]>> it = PEARLS.entrySet().iterator();
      while (it.hasNext()) {
         java.util.Map.Entry<Integer, long[]> en = it.next();
         long[] v = en.getValue();
         boolean gone = !seen.contains(en.getKey());
         // A pearl that vanished close by hit something; one that vanished far just left range.
         if (now > v[0] || gone && v[1] < 48L * 48L) {
            it.remove();
            continue;
         }

         best = Math.min(best, (v[0] - now) / 20.0);
      }

      return best == Double.MAX_VALUE ? -1.0 : Math.max(0.0, best);
   }

   /** Same motion as a thrown pearl: move, then 0.99 drag and 0.03 gravity per tick. */
   private static int ticksToLand(Minecraft mc, ThrownEnderpearl pearl) {
      Vec3 pos = pearl.position();
      Vec3 vel = pearl.getDeltaMovement();
      for (int t = 1; t <= 600; t++) {
         Vec3 next = pos.add(vel);
         BlockHitResult hit = mc.level.clip(new ClipContext(pos, next, ClipContext.Block.COLLIDER, ClipContext.Fluid.NONE, pearl));
         if (hit.getType() != HitResult.Type.MISS || next.y < mc.level.getMinY() - 16) {
            return t;
         }

         pos = next;
         vel = vel.scale(0.99).add(0.0, -0.03, 0.0);
      }

      return 600;
   }

   // ------------------------------------------------------------------ pack / food text

   private static String packText(Minecraft mc) {
      try {
         Collection<Pack> packs = mc.getResourcePackRepository().getSelectedPacks();
         List<String> mine = new ArrayList<>();
         for (Pack p : packs) {
            String id = p.getId();
            if (id.equals("vanilla") || id.startsWith("fabric") || id.equals("server") || id.startsWith("mod_resources")
               || id.contains("xclient") || id.equals("high_contrast") || id.equals("programmer_art")) {
               continue;
            }

            mine.add(p.getTitle().getString().replaceAll("§.", ""));
         }

         if (mine.isEmpty()) {
            return "Default";
         }

         String top = mine.get(mine.size() - 1);
         return mine.size() > 1 ? top + " +" + (mine.size() - 1) : top;
      } catch (Throwable ignored) {
         return "Default";
      }
   }

   private static String foodText(LocalPlayer player) {
      int food = player.getFoodData().getFoodLevel();
      float sat = player.getFoodData().getSaturationLevel();
      String base = String.format(Locale.ROOT, "%d food · %.1f sat", food, sat);
      ItemStack held = player.getMainHandItem();
      FoodProperties props = held.isEmpty() ? null : held.get(DataComponents.FOOD);
      if (props == null) {
         held = player.getOffhandItem();
         props = held.isEmpty() ? null : held.get(DataComponents.FOOD);
      }

      if (props != null && HudOptions.on("food", "held")) {
         base += String.format(Locale.ROOT, " · +%d (+%.1f)", props.nutrition(), props.saturation());
      }

      return base;
   }

   // ------------------------------------------------------------------ drawing

   public static void draw(GuiGraphicsExtractor g, Font font, Minecraft mc) {
      LocalPlayer player = mc.player;
      if (player == null) {
         return;
      }

      g.nextStratum();
      int gw = g.guiWidth();
      int gh = g.guiHeight();
      if (HudPanel.ITEMS.enabled()) {
         drawRows(g, font, mc, HudPanel.ITEMS, itemRows(player), gw, gh);
      }

      if (HudPanel.COOLDOWNS.enabled()) {
         drawRows(g, font, mc, HudPanel.COOLDOWNS, cooldownRows(player), gw, gh);
      }

      if (HudPanel.TARGET.enabled()) {
         LivingEntity t = liveTarget(mc);
         if (t != null) {
            drawTarget(g, font, HudPanel.TARGET, t.getName().getString(), t.getHealth(), t.getMaxHealth(), t.getAbsorptionAmount(),
               t.getArmorValue(), t.distanceTo(player), gw, gh);
         }
      }

      if (HudPanel.TOTEM_POPS.enabled()) {
         List<String[]> rows = popRows(mc);
         if (!rows.isEmpty()) {
            drawPops(g, font, HudPanel.TOTEM_POPS, rows, gw, gh);
         }

         if (HudOptions.on("totem_pops", "alert")) {
            drawPopAlert(g, font, gw, gh);
         }
      }

      if (HudPanel.PEARL_TIMER.enabled()) {
         double s = pearlSeconds(mc);
         if (s >= 0.0) {
            TipsRenderer.drawTip(g, font, HudPanel.PEARL_TIMER, "Pearl", pearlText(s), true);
         }
      }

      if (HudPanel.PACK.enabled()) {
         TipsRenderer.drawTip(g, font, HudPanel.PACK, "Pack", packText(mc), false);
      }
      if (HudPanel.INVENTORY.enabled()) {
         drawInventory(g, font, player, gw, gh);
      }
      // Food & Saturation is drawn on the hunger bar itself (FoodOverlay), not as a panel.
   }

   /** Edit HUD outlines: real content when there is some, a sample otherwise. */
   public static HudBounds previewBounds(HudPanel panel, Font font, Minecraft mc, int gw, int gh) {
      LocalPlayer player = mc.player;
      return switch (panel) {
         case ITEMS -> {
            List<Row> rows = itemRows(player);
            yield rowsBounds(font, panel, rows.isEmpty() ? List.of(new Row(ItemStack.EMPTY, "64", WHITE, -1), new Row(ItemStack.EMPTY, "64", WHITE, -1),
               new Row(ItemStack.EMPTY, "64", WHITE, -1)) : rows, gw, gh);
         }
         case COOLDOWNS -> rowsBounds(font, panel, List.of(new Row(ItemStack.EMPTY, "0.0s", WHITE, 0.5F), new Row(ItemStack.EMPTY, "0.0s", WHITE, 0.5F)), gw, gh);
         case TARGET -> targetBounds(font, panel, "Opponent", gw, gh);
         case TOTEM_POPS -> popsBounds(font, panel, List.<String[]>of(new String[]{"Player", "2"}, new String[]{"Player", "1"}), gw, gh);
         case PEARL_TIMER -> TipsRenderer.bounds(font, panel, "Pearl", pearlText(0.0), true, gw, gh);
         case PACK -> TipsRenderer.bounds(font, panel, "Pack", packText(mc), false, gw, gh);
         case INVENTORY -> inventoryBounds(panel, gw, gh);
         default -> null;
      };
   }

   /** Splash potions of Instant Health you carry (Pot Counter). */
   public static int healthPots(LocalPlayer player) {
      int n = 0;
      net.minecraft.world.entity.player.Inventory inv = player.getInventory();
      for (int i = 0; i < inv.getContainerSize(); i++) {
         ItemStack s = inv.getItem(i);
         if (!s.is(Items.SPLASH_POTION)) {
            continue;
         }
         net.minecraft.world.item.alchemy.PotionContents pc = s.get(net.minecraft.core.component.DataComponents.POTION_CONTENTS);
         if (pc == null) {
            continue;
         }
         for (net.minecraft.world.effect.MobEffectInstance e : pc.getAllEffects()) {
            if (e.getEffect().value() == net.minecraft.world.effect.MobEffects.INSTANT_HEALTH.value()) {
               n += s.getCount();
               break;
            }
         }
      }
      return n;
   }

   /** Inventory HUD: your 27 main inventory slots, like a chest on screen. */
   private static HudBounds inventoryBounds(HudPanel panel, int gw, int gh) {
      float scale = panel.scale();
      int w = Math.round((9 * 18 + 8) * scale);
      int h = Math.round((3 * 18 + 8) * scale);
      return new HudBounds(panel.resolveX(gw, w), panel.resolveY(gh, h), w, h);
   }

   private static void drawInventory(GuiGraphicsExtractor g, Font font, LocalPlayer player, int gw, int gh) {
      HudPanel panel = HudPanel.INVENTORY;
      HudBounds box = inventoryBounds(panel, gw, gh);
      frame(g, panel, box);
      Matrix3x2fStack pose = g.pose();
      pose.pushMatrix();
      pose.translate(box.x(), box.y());
      pose.scale(panel.scale(), panel.scale());
      net.minecraft.world.entity.player.Inventory inv = player.getInventory();
      for (int i = 0; i < 27; i++) {
         int x = 4 + (i % 9) * 18 + 1;
         int y = 4 + (i / 9) * 18 + 1;
         g.fill(x - 1, y - 1, x + 17, y + 17, 0x22FFFFFF);
         ItemStack s = inv.getItem(9 + i);
         if (!s.isEmpty()) {
            g.item(s, x, y);
            g.itemDecorations(font, s, x, y);
         }
      }
      pose.popMatrix();
   }

   private static void frame(GuiGraphicsExtractor g, HudPanel panel, HudBounds box) {
      float opacity = panel.bgOpacity();
      if (opacity > 0.01F) {
         int bg = HudChrome.withAlpha(0x08080E, opacity);
         int border = HudChrome.applyAlpha(HudChrome.accentBorder(0.28F), Math.max(0.15F, opacity));
         HudChrome.panel(g, box.x(), box.y(), box.w(), box.h(), bg, border);
      }
   }

   private static int rowsTextW(Font font, List<Row> rows) {
      int w = 0;
      for (Row r : rows) {
         w = Math.max(w, font.width(r.text));
      }

      return Math.max(w, rows.stream().anyMatch(r -> r.bar >= 0.0F) ? 30 : 0);
   }

   private static HudBounds rowsBounds(Font font, HudPanel panel, List<Row> rows, int gw, int gh) {
      float scale = panel.scale();
      int contentW = PAD * 2 + ICON + 4 + rowsTextW(font, rows);
      int contentH = PAD * 2 + Math.max(1, rows.size()) * ROW_H - 2;
      int w = Math.round(contentW * scale);
      int h = Math.round(contentH * scale);
      return new HudBounds(panel.resolveX(gw, w), panel.resolveY(gh, h), w, h);
   }

   private static void drawRows(GuiGraphicsExtractor g, Font font, Minecraft mc, HudPanel panel, List<Row> rows, int gw, int gh) {
      if (rows.isEmpty()) {
         return;
      }

      HudBounds box = rowsBounds(font, panel, rows, gw, gh);
      frame(g, panel, box);
      float scale = panel.scale();
      int textW = rowsTextW(font, rows);
      Matrix3x2fStack pose = g.pose();
      pose.pushMatrix();
      pose.translate(box.x(), box.y());
      pose.scale(scale, scale);
      int y = PAD;
      for (Row r : rows) {
         if (!r.icon.isEmpty()) {
            g.item(r.icon, PAD, y);
         }

         int tx = PAD + ICON + 4;
         if (r.bar >= 0.0F) {
            HudChrome.hudText(g, font, r.text, tx, y + 1, r.color, true);
            HudChrome.smoothBox(g, tx, y + 11, textW, 3, 1.5F, 0.0F, TRACK, 0);
            int filled = Math.round(textW * (1.0F - r.bar));
            if (filled > 0) {
               HudChrome.smoothBox(g, tx, y + 11, Math.max(3, filled), 3, 1.5F, 0.0F, HudChrome.accentBright(1.0F), 0);
            }
         } else {
            HudChrome.hudText(g, font, r.text, tx, y + 4, r.color, true);
         }

         y += ROW_H;
      }

      pose.popMatrix();
   }

   private static final int TARGET_W = 128;

   private static HudBounds targetBounds(Font font, HudPanel panel, String name, int gw, int gh) {
      float scale = panel.scale();
      int contentW = Math.max(TARGET_W, PAD * 2 + font.width(name) + 40);
      int contentH = PAD * 2 + 9 + 4 + 5 + 4 + 9;
      int w = Math.round(contentW * scale);
      int h = Math.round(contentH * scale);
      return new HudBounds(panel.resolveX(gw, w), panel.resolveY(gh, h), w, h);
   }

   private static void drawTarget(GuiGraphicsExtractor g, Font font, HudPanel panel, String name, float hp, float max, float absorb, int armor,
      float dist, int gw, int gh) {
      HudBounds box = targetBounds(font, panel, name, gw, gh);
      frame(g, panel, box);
      float scale = panel.scale();
      int innerW = Math.round(box.w() / scale) - PAD * 2;
      Matrix3x2fStack pose = g.pose();
      pose.pushMatrix();
      pose.translate(box.x(), box.y());
      pose.scale(scale, scale);
      int x = PAD;
      int y = PAD;
      HudChrome.hudText(g, font, name, x, y, WHITE, true);
      if (HudOptions.on("target", "distance")) {
         String d = String.format(Locale.ROOT, "%.1fm", dist);
         HudChrome.hudText(g, font, d, x + innerW - font.width(d), y, MUTE, true);
      }
      y += 9 + 4;
      float pct = max <= 0.0F ? 0.0F : Math.max(0.0F, Math.min(1.0F, hp / max));
      int color = pct > 0.6F ? GREEN : pct > 0.3F ? YELLOW : RED;
      HudChrome.smoothBox(g, x, y, innerW, 5, 2.5F, 0.0F, TRACK, 0);
      int filled = Math.round(innerW * pct);
      if (filled > 0) {
         HudChrome.smoothBox(g, x, y, Math.max(5, filled), 5, 2.5F, 0.0F, color, 0);
      }

      y += 5 + 4;
      String health = String.format(Locale.ROOT, "%.1f / %.0f", hp / 2.0F, max / 2.0F) + " ❤" + (absorb > 0.0F ? String.format(Locale.ROOT, "  +%.0f", absorb / 2.0F) : "");
      HudChrome.hudText(g, font, health, x, y, color, true);
      if (armor > 0 && HudOptions.on("target", "armor")) {
         String a = "Armor " + armor;
         HudChrome.hudText(g, font, a, x + innerW - font.width(a), y, MUTE, true);
      }

      pose.popMatrix();
   }

   private static HudBounds popsBounds(Font font, HudPanel panel, List<String[]> rows, int gw, int gh) {
      float scale = panel.scale();
      int w0 = font.width("TOTEM POPS");
      for (String[] r : rows) {
         w0 = Math.max(w0, font.width(r[0]) + 14 + font.width(r[1]));
      }

      int contentW = Math.max(90, w0 + PAD * 2 + 4);
      int contentH = PAD * 2 + (HudOptions.showTitle("totem_pops") ? 9 + 4 : 0) + rows.size() * 11 - 2;
      int w = Math.round(contentW * scale);
      int h = Math.round(contentH * scale);
      return new HudBounds(panel.resolveX(gw, w), panel.resolveY(gh, h), w, h);
   }

   private static void drawPops(GuiGraphicsExtractor g, Font font, HudPanel panel, List<String[]> rows, int gw, int gh) {
      HudBounds box = popsBounds(font, panel, rows, gw, gh);
      frame(g, panel, box);
      float scale = panel.scale();
      int innerW = Math.round(box.w() / scale) - PAD * 2;
      Matrix3x2fStack pose = g.pose();
      pose.pushMatrix();
      pose.translate(box.x(), box.y());
      pose.scale(scale, scale);
      int y = PAD;
      if (HudOptions.showTitle("totem_pops")) {
         HudChrome.labelUpper(g, font, "Totem pops", PAD, PAD);
         y = PAD + 9 + 4;
      }
      for (String[] r : rows) {
         boolean self = r.length > 2 && "1".equals(r[2]);
         HudChrome.hudText(g, font, r[0], PAD, y, nameColor(self), true);
         int n = Integer.parseInt(r[1]);
         HudChrome.hudText(g, font, r[1], PAD + innerW - font.width(r[1]), y, countColor(n), true);
         y += 11;
      }

      pose.popMatrix();
   }
}
