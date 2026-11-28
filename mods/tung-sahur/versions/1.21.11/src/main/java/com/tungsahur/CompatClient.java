package com.tungsahur;

import net.minecraft.client.Minecraft;
import net.minecraft.client.gui.screens.Screen;
import net.minecraft.client.renderer.entity.state.HumanoidRenderState;

/** Small client calls that differ between Minecraft versions (this copy: 26.1 and older, where Minecraft still owns setScreen). */
public final class CompatClient {
   private CompatClient() {
   }

   public static void setScreen(Screen screen) {
      Minecraft.getInstance().setScreen(screen);
   }

   /** Arm swing progress 0..1. */
   public static float swing(HumanoidRenderState state) {
      return state.attackTime;
   }

   /** Opaque entity texture drawn from both sides. */
   public static net.minecraft.client.renderer.rendertype.RenderType cutoutNoCull(net.minecraft.resources.Identifier texture) {
      return net.minecraft.client.renderer.rendertype.RenderTypes.entityCutoutNoCull(texture);
   }
}
