package com.xclienttitle;

import net.minecraft.client.model.Model;
import net.minecraft.client.model.geom.ModelPart;
import net.minecraft.client.renderer.rendertype.RenderTypes;
import net.minecraft.util.Unit;
import org.joml.Quaternionf;

/** Vanilla cape layer, posed the same way PlayerCapeModel does from lean/flap angles (degrees). */
public final class CapeModel extends Model.Simple {
    private final ModelPart cape;

    float lean;
    float flap;
    float sideLean;

    public CapeModel(ModelPart root) {
        super(root, RenderTypes::entitySolid);
        this.cape = root.getChild("body").getChild("cape");
    }

    @Override
    public void setupAnim(Unit unit) {
        super.setupAnim(unit);
        applyPose();
    }

    void applyPose() {
        resetPose();
        float rad = (float) Math.PI / 180f;
        cape.rotateBy(new Quaternionf()
            .rotateY(-(float) Math.PI)
            .rotateX((6f + lean / 2f + flap) * rad)
            .rotateZ(sideLean / 2f * rad)
            .rotateY((180f - sideLean / 2f) * rad));
    }
}
