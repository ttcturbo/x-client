package com.xclienttitle;

import net.minecraft.client.model.Model;
import net.minecraft.client.model.geom.ModelPart;
import net.minecraft.client.renderer.rendertype.RenderTypes;
import net.minecraft.util.Unit;

/**
 * Player model whose limbs follow a scripted pose. Model#setupAnim resets the pose before
 * every draw, so the pose is re-applied there instead of being set once.
 */
public final class WavingPlayerModel extends Model.Simple {
    private final ModelPart head;
    private final ModelPart body;
    private final ModelPart rightArm;
    private final ModelPart leftArm;
    private final ModelPart rightLeg;
    private final ModelPart leftLeg;

    // Pose, in radians, written by the screen each frame.
    float walkSwing;
    float waveLift;
    float waveSwing;
    float headYaw;
    float headPitch;
    float headRoll;
    float breathe;

    public WavingPlayerModel(ModelPart root) {
        super(root, RenderTypes::entityTranslucent);
        this.head = root.getChild("head");
        this.body = root.getChild("body");
        this.rightArm = root.getChild("right_arm");
        this.leftArm = root.getChild("left_arm");
        this.rightLeg = root.getChild("right_leg");
        this.leftLeg = root.getChild("left_leg");
    }

    @Override
    public void setupAnim(Unit unit) {
        super.setupAnim(unit);
        applyPose();
    }

    void applyPose() {
        resetPose();

        // Walk cycle: legs and arms swing opposite each other.
        rightLeg.xRot = walkSwing;
        leftLeg.xRot = -walkSwing;
        rightArm.xRot = -walkSwing * 0.8f;
        leftArm.xRot = walkSwing * 0.8f;

        // Arms hang slightly out and breathe.
        rightArm.zRot = 0.05f + breathe;
        leftArm.zRot = -0.05f - breathe;

        // Wave: right arm swings up past the head and rocks side to side.
        if (waveLift > 0f) {
            rightArm.zRot = lerp(waveLift, rightArm.zRot, 2.65f + waveSwing);
            rightArm.xRot = lerp(waveLift, rightArm.xRot, -0.25f);
        }

        head.yRot = headYaw;
        head.xRot = headPitch;
        head.zRot = headRoll;
        body.yRot = 0f;
    }

    private static float lerp(float t, float a, float b) {
        return a + (b - a) * t;
    }
}
