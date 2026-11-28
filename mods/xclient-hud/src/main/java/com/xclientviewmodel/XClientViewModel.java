package com.xclientviewmodel;

import com.mojang.blaze3d.vertex.PoseStack;
import com.mojang.math.Axis;
import java.util.function.DoubleSupplier;
import net.minecraft.util.Mth;
import org.joml.Matrix4f;
import org.joml.Quaternionf;
import org.slf4j.Logger;
import org.slf4j.LoggerFactory;

/**
 * View Model is part of the X Client HUD mod: a Right Shift menu module (off until the player turns it on),
 * opened from its tile there. There is no key of its own. The package keeps its old name so GreyLine's
 * reflection hooks still find it (the HUD mod "provides" the old xclientviewmodel id).
 */
public final class XClientViewModel {
    public static final Logger LOG = LoggerFactory.getLogger("xclientviewmodel");

    private XClientViewModel() {
    }

    /**
     * How much of the main-hand transform to apply, 0..1. Other mods can set this to fade the settings out while
     * they play their own animation (GreyLine does during its blade inspect).
     */
    public static volatile DoubleSupplier mainHandStrength = () -> 1.0;

    /**
     * Undoes one hand's rotation settings, so an item vanilla holds at its own angle (a bow, a shield) keeps that
     * angle while the arm holding it stays turned. Call it at the fist, right before the item is drawn.
     */
    public static void unturn(PoseStack pose, boolean mainHand, int side) {
        if (ViewModelConfig.get().itemFollowsHand) return;
        ViewModelConfig.Hand h = ViewModelConfig.get().hand(mainHand);
        float w = mainHand ? Mth.clamp((float) mainHandStrength.getAsDouble(), 0.0F, 1.0F) : 1.0F;
        if (h.roll != 0) rot(pose, Axis.ZP.rotationDegrees(-w * h.roll * side));
        if (h.yaw != 0) rot(pose, Axis.YP.rotationDegrees(-w * h.yaw * side));
        if (h.pitch != 0) rot(pose, Axis.XP.rotationDegrees(-w * h.pitch));
    }

    /**
     * Rotate the pose. Minecraft 26.2 has PoseStack.mulPose(Quaternionfc) and 26.3 renamed it to rotate;
     * mulPose(Matrix4fc) exists in both, so this works on either.
     */
    public static void rot(PoseStack pose, Quaternionf q) {
        pose.mulPose(new Matrix4f().rotation(q));
    }
}
