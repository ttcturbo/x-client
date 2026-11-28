package com.xclienthud;

import net.minecraft.client.gui.Font;
import net.minecraft.client.gui.GuiGraphicsExtractor;
import net.minecraft.client.player.LocalPlayer;
import net.minecraft.world.entity.EquipmentSlot;
import net.minecraft.world.item.ItemStack;
import org.joml.Matrix3x2fStack;

/**
 * Armor status: one rounded card per piece with the full-size item, its remaining durability and
 * a smooth bar. Colors go green to yellow to red as the piece wears down, and the card glows red
 * once a piece drops below 10%.
 */
public final class ArmorRenderer {
   private static final EquipmentSlot[] ARMOR_ORDER = new EquipmentSlot[]{EquipmentSlot.HEAD, EquipmentSlot.CHEST, EquipmentSlot.LEGS, EquipmentSlot.FEET};
   private static final int PAD = 4;
   private static final int ICON = 16;
   private static final int ROW_H = 20;
   private static final int ROW_GAP = 2;
   private static final int TEXT_GAP = 5;
   private static final int MIN_INFO_W = 30;
   private static final int BAR_H = 3;
   private static final int CARD_BG = 0x66000000;
   private static final int CARD_BORDER = 0x1CFFFFFF;
   private static final int TRACK = 0x70000000;
   private static final int GREEN = 0xFF5CE07A;
   private static final int YELLOW = 0xFFFFD45A;
   private static final int RED = 0xFFFF5A5A;

   private ArmorRenderer() {
   }

   public static HudBounds bounds(Font font, LocalPlayer player, int guiW, int guiH) {
      ArmorRenderer.Layout layout = player == null ? null : measure(font, player);
      int contentW = layout == null ? PAD * 2 + ICON + TEXT_GAP + MIN_INFO_W + 4 : layout.contentW;
      int contentH = layout == null ? height(ARMOR_ORDER.length) : layout.contentH;
      float scale = HudPanel.ARMOR.scale();
      int w = Math.round(contentW * scale);
      int h = Math.round(contentH * scale);
      return new HudBounds(HudPanel.ARMOR.resolveX(guiW, w), HudPanel.ARMOR.resolveY(guiH, h), w, h);
   }

   private static int height(int rows) {
      return PAD * 2 + rows * ROW_H + Math.max(0, rows - 1) * ROW_GAP;
   }

   public static void draw(GuiGraphicsExtractor graphics, Font font, LocalPlayer player) {
      if (ModMenuPrefs.on("armor") && player != null) {
         ArmorRenderer.Layout layout = measure(font, player);
         if (layout != null) {
            float scale = HudPanel.ARMOR.scale();
            float opacity = HudPanel.ARMOR.bgOpacity();
            HudBounds box = bounds(font, player, graphics.guiWidth(), graphics.guiHeight());
            graphics.nextStratum();
            if (opacity > 0.01F) {
               int bg = HudChrome.withAlpha(0x08080E, opacity * 0.85F);
               int border = HudChrome.applyAlpha(HudChrome.accentBorder(0.3F), Math.max(0.15F, opacity));
               HudChrome.hudBox(graphics, box.x(), box.y(), box.w(), box.h(), 6.0F * scale, bg);
            }

            Matrix3x2fStack pose = graphics.pose();
            pose.pushMatrix();
            pose.translate(box.x(), box.y());
            pose.scale(scale, scale);
            pose.translate(PAD, PAD);
            int cardW = layout.contentW - PAD * 2;
            int row = 0;
            if (layout.showHeld) {
               drawRow(graphics, font, player, layout.held, row++, cardW, ARMOR_ORDER.length);
            }

            for (int i = 0; i < ARMOR_ORDER.length; i++) {
               ItemStack stack = layout.stacks[i];
               if (layout.anyArmor) {
                  if (stack != null && !stack.isEmpty()) {
                     drawRow(graphics, font, player, stack, row, cardW, i);
                  } else {
                     drawEmptyRow(graphics, row, cardW);
                  }
                  row++;
               }
            }

            pose.popMatrix();
         }
      }
   }

   private static void drawRow(GuiGraphicsExtractor g, Font font, LocalPlayer player, ItemStack stack, int row, int cardW, int seed) {
      int y = row * (ROW_H + ROW_GAP);
      int remaining = remainingDurability(stack);
      float pct = remaining >= 0 ? durabilityPct(stack) : 1.0F;
      boolean low = remaining >= 0 && pct < 0.1F;
      int cardBorder = low ? HudChrome.withAlpha(RED & 0xFFFFFF, 0.65F) : CARD_BORDER;
      HudChrome.smoothBox(g, 0, y, cardW, ROW_H, 4.5F, 0.5F, low ? 0x55400000 : CARD_BG, cardBorder);
      g.item(player, stack, 2, y + (ROW_H - ICON) / 2, seed);
      int tx = 2 + ICON + TEXT_GAP;
      int infoW = cardW - tx - 4;
      if (remaining >= 0) {
         int color = durabilityColor(pct);
         String text = label(player, stack, remaining);
         boolean bar = HudOptions.on("armor", "bar");
         if (!text.isEmpty()) {
            HudChrome.hudText(g, font, text, tx, bar ? y + 3 : y + (ROW_H - 8) / 2, color, true);
         }

         int barY = y + ROW_H - BAR_H - 3;
         if (!bar) {
            return;
         }

         HudChrome.smoothBox(g, tx, barY, infoW, BAR_H, 1.5F, 0.0F, TRACK, 0);
         int filled = Math.round(infoW * pct);
         if (filled > 0) {
            HudChrome.smoothBox(g, tx, barY, Math.max(BAR_H, filled), BAR_H, 1.5F, 0.0F, color, 0);
         }
      } else if (stack.getCount() > 1) {
         HudChrome.hudText(g, font, "x" + stack.getCount(), tx, y + (ROW_H - 8) / 2, 0xE6FFFFFF, true);
      }
   }

   /** Keeps the column steady when a slot is empty, so pieces don't jump around as you swap gear. */
   private static void drawEmptyRow(GuiGraphicsExtractor g, int row, int cardW) {
      int y = row * (ROW_H + ROW_GAP);
      HudChrome.smoothBox(g, 0, y, cardW, ROW_H, 4.5F, 0.5F, 0x26000000, 0x0FFFFFFF);
   }

   private static ArmorRenderer.Layout measure(Font font, LocalPlayer player) {
      ItemStack[] stacks = new ItemStack[ARMOR_ORDER.length];
      boolean anyArmor = false;

      for (int i = 0; i < ARMOR_ORDER.length; i++) {
         EquipmentSlot slot = ARMOR_ORDER[i];
         ItemStack stack = slot.isArmor() ? player.getItemBySlot(slot) : ItemStack.EMPTY;
         stacks[i] = stack;
         if (!stack.isEmpty()) {
            anyArmor = true;
         }
      }

      ItemStack held = player.getMainHandItem();
      boolean showHeld = !held.isEmpty() && held.isDamageableItem() && HudOptions.on("armor", "held");
      if (!anyArmor && !showHeld) {
         return null;
      }

      int infoW = MIN_INFO_W;
      for (ItemStack stack : stacks) {
         int remaining = stack.isEmpty() ? -1 : remainingDurability(stack);
         if (remaining >= 0) {
            infoW = Math.max(infoW, font.width(label(player, stack, remaining)) + 2);
         }
      }

      if (showHeld) {
         infoW = Math.max(infoW, font.width(label(player, held, remainingDurability(held))) + 2);
      }

      int rows = (anyArmor ? ARMOR_ORDER.length : 0) + (showHeld ? 1 : 0);
      int contentW = PAD * 2 + 2 + ICON + TEXT_GAP + infoW + 4;
      return new ArmorRenderer.Layout(stacks, held, showHeld, anyArmor, contentW, height(rows));
   }

   /** "312 · 87% · P4": durability left, percent, and Protection level when the piece has it. */
   private static String label(LocalPlayer player, ItemStack stack, int remaining) {
      StringBuilder sb = new StringBuilder();
      if (HudOptions.on("armor", "number")) {
         sb.append(remaining);
      }

      if (HudOptions.on("armor", "pct")) {
         sb.append(sb.length() > 0 ? " · " : "").append(Math.round(durabilityPct(stack) * 100.0F)).append('%');
      }

      if (HudOptions.on("armor", "ench")) {
         String e = enchants(player, stack);
         if (!e.isEmpty()) {
            sb.append(sb.length() > 0 ? " · " : "").append(e);
         }
      }

      return sb.toString();
   }

   /** "P4 U3 M": Protection (any kind), Unbreaking and Mending, the ones PvP players check. */
   private static String enchants(LocalPlayer player, ItemStack stack) {
      try {
         var reg = player.level().registryAccess().lookupOrThrow(net.minecraft.core.registries.Registries.ENCHANTMENT);
         StringBuilder sb = new StringBuilder();
         int prot = level(reg, net.minecraft.world.item.enchantment.Enchantments.PROTECTION, stack);
         int bp = level(reg, net.minecraft.world.item.enchantment.Enchantments.BLAST_PROTECTION, stack);
         int pp = level(reg, net.minecraft.world.item.enchantment.Enchantments.PROJECTILE_PROTECTION, stack);
         int fp = level(reg, net.minecraft.world.item.enchantment.Enchantments.FIRE_PROTECTION, stack);
         if (prot > 0) {
            sb.append("P").append(prot);
         } else if (bp > 0) {
            sb.append("BP").append(bp);
         } else if (pp > 0) {
            sb.append("PP").append(pp);
         } else if (fp > 0) {
            sb.append("FP").append(fp);
         }

         int sharp = level(reg, net.minecraft.world.item.enchantment.Enchantments.SHARPNESS, stack);
         if (sharp > 0) {
            sb.append(sb.length() > 0 ? " " : "").append("S").append(sharp);
         }

         int unb = level(reg, net.minecraft.world.item.enchantment.Enchantments.UNBREAKING, stack);
         if (unb > 0) {
            sb.append(sb.length() > 0 ? " " : "").append("U").append(unb);
         }

         if (level(reg, net.minecraft.world.item.enchantment.Enchantments.MENDING, stack) > 0) {
            sb.append(sb.length() > 0 ? " " : "").append("M");
         }

         return sb.toString();
      } catch (Throwable ignored) {
         return "";
      }
   }

   private static int level(net.minecraft.core.HolderLookup.RegistryLookup<net.minecraft.world.item.enchantment.Enchantment> reg,
      net.minecraft.resources.ResourceKey<net.minecraft.world.item.enchantment.Enchantment> key, ItemStack stack) {
      return reg.get(key).map(h -> net.minecraft.world.item.enchantment.EnchantmentHelper.getItemEnchantmentLevel(h, stack)).orElse(0);
   }

   private static int remainingDurability(ItemStack stack) {
      if (!stack.isDamageableItem()) {
         return -1;
      }

      int max = stack.getMaxDamage();
      return max <= 0 ? -1 : Math.max(0, max - stack.getDamageValue());
   }

   private static float durabilityPct(ItemStack stack) {
      int max = stack.getMaxDamage();
      return max <= 0 ? 1.0F : (float)Math.max(0, max - stack.getDamageValue()) / max;
   }

   /** Green above 60%, fading through yellow to red at 0%. */
   private static int durabilityColor(float pct) {
      if (pct >= 0.6F) {
         return GREEN;
      }
      return pct >= 0.3F ? HudChrome.lerpArgb(YELLOW, GREEN, (pct - 0.3F) / 0.3F) : HudChrome.lerpArgb(RED, YELLOW, pct / 0.3F);
   }

   private record Layout(ItemStack[] stacks, ItemStack held, boolean showHeld, boolean anyArmor, int contentW, int contentH) {
   }
}
