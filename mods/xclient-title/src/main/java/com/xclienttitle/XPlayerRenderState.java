package com.xclienttitle;

import net.minecraft.client.gui.navigation.ScreenRectangle;
import net.minecraft.client.renderer.state.gui.pip.PictureInPictureRenderState;
import net.minecraft.resources.Identifier;

/** Like vanilla GuiSkinRenderState, plus an optional cape drawn in the same pass (shared depth). */
public record XPlayerRenderState(
    WavingPlayerModel model,
    Identifier skin,
    CapeModel capeModel,
    Identifier cape,
    float rotationX,
    float rotationY,
    float pivotY,
    int x0,
    int y0,
    int x1,
    int y1,
    float scale,
    ScreenRectangle scissorArea,
    ScreenRectangle bounds
) implements PictureInPictureRenderState {
    public XPlayerRenderState(WavingPlayerModel model, Identifier skin, CapeModel capeModel, Identifier cape,
                              float rotationX, float rotationY, float pivotY,
                              int x0, int y0, int x1, int y1, float scale, ScreenRectangle scissorArea) {
        this(model, skin, capeModel, cape, rotationX, rotationY, pivotY, x0, y0, x1, y1, scale, scissorArea,
            PictureInPictureRenderState.getBounds(x0, y0, x1, y1, scissorArea));
    }
}
