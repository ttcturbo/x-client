package com.xclienthud;

import net.minecraft.client.gui.GuiGraphicsExtractor;
import net.minecraft.client.renderer.RenderPipelines;
import net.minecraft.core.component.DataComponents;
import net.minecraft.resources.Identifier;
import net.minecraft.world.effect.MobEffects;
import net.minecraft.world.entity.player.Player;
import net.minecraft.world.food.FoodData;
import net.minecraft.world.food.FoodProperties;
import net.minecraft.world.item.ItemStack;

/**
 * Food & Saturation, drawn on the vanilla hunger bar (AppleSkin style) instead of as a text panel:
 * a gold outline on each shank for the saturation you have, and flashing shanks/outlines that show
 * what the food in your hand would restore.
 *
 * Called at the end of Hud.extractFood(graphics, player, top, right); shank i sits at x = right - i*8 - 9.
 */
public final class FoodOverlay {
   private static final Identifier FULL = Identifier.withDefaultNamespace("hud/food_full");
   private static final Identifier HALF = Identifier.withDefaultNamespace("hud/food_half");
   private static final Identifier FULL_HUNGER = Identifier.withDefaultNamespace("hud/food_full_hunger");
   private static final Identifier HALF_HUNGER = Identifier.withDefaultNamespace("hud/food_half_hunger");
   private static final int GOLD = 0xFFFFC21F;

   /** The shank's outline (vanilla food_empty minus the meat of food_full), 9x9. */
   private static final String[] OUTLINE = {
      "..##.....",
      ".#..#....",
      "#....#...",
      "#.....#..",
      ".#....#..",
      "..#...#..",
      "...###.##",
      "......#.#",
      "......##.",
   };

   private FoodOverlay() {
   }

   public static void draw(GuiGraphicsExtractor g, Player player, int top, int right) {
      if (player == null || !ModMenuPrefs.on("food")) {
         return;
      }

      FoodData data = player.getFoodData();
      int food = data.getFoodLevel();
      float sat = data.getSaturationLevel();
      FoodProperties held = heldFood(player);
      boolean preview = held != null && HudOptions.on("food", "held") && (food < 20 || held.canAlwaysEat());
      int newFood = preview ? Math.min(20, food + held.nutrition()) : food;
      float newSat = preview ? Math.min(newFood, sat + held.saturation()) : sat;
      // Slow pulse like AppleSkin: 0.15..0.75 alpha.
      float pulse = 0.45F + 0.3F * (float)Math.sin(System.currentTimeMillis() / 160.0);
      int flashAlpha = Math.round(255 * pulse);

      for (int i = 0; i < 10; i++) {
         int x = right - i * 8 - 9;
         // Flashing shanks for the hunger the held food restores.
         // Shank i holds hunger points 2i+1 and 2i+2: flash it when it isn't full now but will gain some.
         if (preview && newFood > i * 2 && food < i * 2 + 2) {
            boolean hunger = player.hasEffect(MobEffects.HUNGER);
            boolean whole = newFood >= i * 2 + 2;
            Identifier sprite = whole ? (hunger ? FULL_HUNGER : FULL) : (hunger ? HALF_HUNGER : HALF);
            g.blitSprite(RenderPipelines.GUI_TEXTURED, sprite, x, top, 9, 9, (flashAlpha << 24) | 0xFFFFFF);
         }

         if (HudOptions.on("food", "saturation")) {
            float have = Math.max(0.0F, Math.min(2.0F, sat - i * 2));
            float will = Math.max(0.0F, Math.min(2.0F, newSat - i * 2));
            if (have > 0.0F) {
               outline(g, x, top, have, GOLD);
            }
            if (will > have) {
               outline(g, x, top, will, (flashAlpha << 24) | (GOLD & 0xFFFFFF));
            }
         }
      }
   }

   /** Gold outline over one shank; `amount` 0..2 saturation points, drawn in quarters from the right. */
   private static void outline(GuiGraphicsExtractor g, int x, int y, float amount, int color) {
      int quarters = Math.max(1, Math.min(4, (int)Math.ceil(amount * 2.0F)));
      int from = 9 - Math.round(9 * quarters / 4.0F);
      for (int row = 0; row < 9; row++) {
         String line = OUTLINE[row];
         for (int col = from; col < 9; col++) {
            if (line.charAt(col) == '#') {
               g.fill(x + col, y + row, x + col + 1, y + row + 1, color);
            }
         }
      }
   }

   private static FoodProperties heldFood(Player player) {
      FoodProperties props = food(player.getMainHandItem());
      return props != null ? props : food(player.getOffhandItem());
   }

   private static FoodProperties food(ItemStack stack) {
      return stack == null || stack.isEmpty() ? null : stack.get(DataComponents.FOOD);
   }
}
