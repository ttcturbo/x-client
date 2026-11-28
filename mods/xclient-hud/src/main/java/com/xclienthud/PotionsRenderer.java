package com.xclienthud;

import java.util.ArrayList;
import java.util.Collection;
import java.util.Comparator;
import java.util.List;
import net.minecraft.client.Minecraft;
import net.minecraft.client.gui.Font;
import net.minecraft.client.gui.GuiGraphicsExtractor;
import net.minecraft.client.gui.Hud;
import net.minecraft.client.player.LocalPlayer;
import net.minecraft.client.renderer.RenderPipelines;
import net.minecraft.core.Holder;
import net.minecraft.network.chat.Component;
import net.minecraft.resources.Identifier;
import net.minecraft.world.effect.MobEffect;
import net.minecraft.world.effect.MobEffectInstance;
import net.minecraft.world.effect.MobEffectUtil;
import org.joml.Matrix3x2fStack;

public final class PotionsRenderer {
   private static final int ICON = 18;
   private static final int ROW = 20;
   private static final int TEXT_GAP = 4;

   private PotionsRenderer() {
   }

   public static void draw(GuiGraphicsExtractor graphics, Font font, Minecraft mc) {
      if (ModMenuPrefs.on("potions")) {
         LocalPlayer player = mc.player;
         if (player != null) {
            List<MobEffectInstance> effects = visibleEffects(player);
            if (!effects.isEmpty()) {
               float scale = HudPanel.POTIONS.scale();
               float opacity = HudPanel.POTIONS.bgOpacity();
               HudBounds box = bounds(font, effects, graphics.guiWidth(), graphics.guiHeight());
               graphics.nextStratum();
               int bg = HudChrome.withAlpha(526350, opacity);
               int border = HudChrome.applyAlpha(HudChrome.accentBorder(0.28F), Math.max(0.15F, opacity));
               if (opacity > 0.01F) {
                  HudChrome.panel(graphics, box.x(), box.y(), box.w(), box.h(), bg, border);
               }

               Matrix3x2fStack pose = graphics.pose();
               pose.pushMatrix();
               pose.translate(box.x(), box.y());
               pose.scale(scale, scale);
               int x = 10;
               int y = 8;

               for (MobEffectInstance inst : effects) {
                  Holder<MobEffect> holder = inst.getEffect();
                  Identifier sprite = Hud.getMobEffectSprite(holder);
                  graphics.blitSprite(RenderPipelines.GUI_TEXTURED, sprite, x, y, 18, 18);
                  String amp = inst.getAmplifier() > 0 ? " " + roman(inst.getAmplifier() + 1) : "";
                  Component dur = MobEffectUtil.formatDuration(inst, 1.0F, 20.0F);
                  String label = amp.isEmpty() ? dur.getString() : amp.trim() + " · " + dur.getString();
                  HudChrome.hudText(graphics, font, label, x + 18 + 4, y + Math.max(0, (18 - 9) / 2) + 1, -1, false);
                  y += 20;
               }

               pose.popMatrix();
            }
         }
      }
   }

   public static HudBounds bounds(Font font, LocalPlayer player, int guiW, int guiH) {
      return bounds(font, visibleEffects(player), guiW, guiH);
   }

   public static HudBounds bounds(Font font, List<MobEffectInstance> effects, int guiW, int guiH) {
      float scale = HudPanel.POTIONS.scale();
      int rows = Math.max(1, effects.size());
      int maxText = 36;

      for (MobEffectInstance inst : effects) {
         Component dur = MobEffectUtil.formatDuration(inst, 1.0F, 20.0F);
         String amp = inst.getAmplifier() > 0 ? roman(inst.getAmplifier() + 1) + " · " : "";
         maxText = Math.max(maxText, font.width(amp + dur.getString()));
      }

      int w = Math.round((42 + maxText) * scale);
      int h = Math.round((16 + rows * 20 - 2) * scale);
      int x = HudPanel.POTIONS.resolveX(guiW, w);
      int y = HudPanel.POTIONS.resolveY(guiH, h);
      return new HudBounds(x, y, w, h);
   }

   private static List<MobEffectInstance> visibleEffects(LocalPlayer player) {
      Collection<MobEffectInstance> raw = player.getActiveEffects();
      List<MobEffectInstance> list = new ArrayList<>();
      if (raw == null) {
         return list;
      }

      for (MobEffectInstance inst : raw) {
         if (inst != null && inst.showIcon()) {
            list.add(inst);
         }
      }

      list.sort(
         Comparator.<MobEffectInstance, Boolean>comparing(e -> !((MobEffect)e.getEffect().value()).isBeneficial())
            .thenComparingInt(MobEffectInstance::getAmplifier)
            .reversed()
      );
      return list;
   }

   private static String roman(int n) {
      return switch (n) {
         case 1 -> "I";
         case 2 -> "II";
         case 3 -> "III";
         case 4 -> "IV";
         case 5 -> "V";
         default -> Integer.toString(n);
      };
   }
}
