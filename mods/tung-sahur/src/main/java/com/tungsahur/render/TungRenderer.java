package com.tungsahur.render;

import com.mojang.blaze3d.vertex.PoseStack;
import com.tungsahur.TungSahurClient;
import net.minecraft.client.renderer.SubmitNodeCollector;
import net.minecraft.client.renderer.rendertype.RenderType;
import net.minecraft.client.renderer.rendertype.RenderTypes;

/** Tung Tung Sahur for the kill effect: loaded the first time he is needed, then kept. */
public final class TungRenderer {
   private static CharacterModel tung;
   private static boolean broken;

   private TungRenderer() {
   }

   public static CharacterModel tung() {
      if (tung == null && !broken) {
         try {
            tung = CharacterModel.load("tung");
         } catch (RuntimeException e) {
            broken = true;
            TungSahurClient.LOG.error("Tung Tung Sahur model failed to load", e);
         }
      }

      return tung;
   }

   /** Submits the model with the given pose at the pose stack's origin. */
   public static void draw(CharacterModel model, CharacterModel.Pose pose, PoseStack poseStack, SubmitNodeCollector collector, int light, int overlay, float alpha) {
      final CharacterModel.Pose p = copy(pose);
      final int color = Glow.withAlpha(0xFFFFFF, alpha);
      RenderType type = alpha < 0.999F ? RenderTypes.entityTranslucent(model.texture) : RenderTypes.entityCutout(model.texture);
      collector.submitCustomGeometry(poseStack, type, (pp, vc) -> model.draw(vc, pp, p, light, overlay, color));
   }

   private static CharacterModel.Pose copy(CharacterModel.Pose s) {
      CharacterModel.Pose p = new CharacterModel.Pose();
      p.armRX = s.armRX;
      p.armRZ = s.armRZ;
      p.armLX = s.armLX;
      p.armLZ = s.armLZ;
      p.legRX = s.legRX;
      p.legLX = s.legLX;
      p.jaw = s.jaw;
      return p;
   }
}
