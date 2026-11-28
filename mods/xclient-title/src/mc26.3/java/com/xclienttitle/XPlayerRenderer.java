package com.xclienttitle;

import com.mojang.blaze3d.platform.Lighting;
import com.mojang.blaze3d.systems.RenderSystem;
import com.mojang.blaze3d.vertex.PoseStack;
import com.mojang.math.Axis;
import net.minecraft.client.Minecraft;
import net.minecraft.client.gui.render.pip.PictureInPictureRenderer;
import net.minecraft.client.renderer.SubmitNodeCollector;
import net.minecraft.client.renderer.texture.OverlayTexture;
import net.minecraft.util.Unit;

/** Same transform as vanilla GuiSkinRenderer, but submits the cape alongside the body (Minecraft 26.3). */
public final class XPlayerRenderer extends PictureInPictureRenderer<XPlayerRenderState> {
    private static final int FULL_BRIGHT = 15728880;

    @Override
    public Class<XPlayerRenderState> getRenderStateClass() {
        return XPlayerRenderState.class;
    }

    @Override
    protected void renderToTexture(XPlayerRenderState state, PoseStack pose, SubmitNodeCollector collector) {
        Minecraft mc = Minecraft.getInstance();
        mc.gameRenderer.lighting().setupFor(Lighting.Entry.PLAYER_SKIN);
        int guiScale = mc.gameRenderer.gameRenderState().windowRenderState.guiScale;
        float scale = state.scale() * guiScale;
        RenderSystem.getModelViewStack().rotateAround(
            Axis.XP.rotationDegrees(state.rotationX()), 0f, scale * -state.pivotY(), 0f);
        pose.rotate(Axis.YP.rotationDegrees(-state.rotationY()));
        pose.translate(0f, -1.6010001f, 0f);

        collector.submitModel(state.model(), Unit.INSTANCE, pose, state.skin(), FULL_BRIGHT, OverlayTexture.NO_OVERLAY, 0);
        if (state.capeModel() != null && state.cape() != null) {
            collector.submitModel(state.capeModel(), Unit.INSTANCE, pose, state.cape(), FULL_BRIGHT, OverlayTexture.NO_OVERLAY, 0);
        }
    }

    @Override
    protected String getTextureLabel() {
        return "xclient title player";
    }
}
