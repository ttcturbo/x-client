package com.xclienthud.particles;

import net.minecraft.client.Minecraft;
import net.minecraft.client.gui.GuiGraphicsExtractor;
import net.minecraft.client.gui.screens.Screen;
import net.minecraft.client.input.CharacterEvent;
import net.minecraft.client.input.KeyEvent;
import net.minecraft.client.input.MouseButtonEvent;
import net.minecraft.network.chat.Component;
import net.minecraft.world.item.ItemStack;

/** Opens the {@link EditorPanel} from the mod menu and goes back there when it closes. */
public final class ParticleEditorScreen extends Screen {
	private final Screen parent;
	private final EditorPanel panel = new EditorPanel(this::onClose);

	public ParticleEditorScreen(final Screen parent) {
		super(Component.literal("Particle Editor"));
		this.parent = parent;
	}

	@Override
	public void extractRenderState(final GuiGraphicsExtractor graphics, final int mouseX, final int mouseY, final float delta) {
		super.extractRenderState(graphics, mouseX, mouseY, delta);
		panel.draw(new ExtractorGfx(graphics), mouseX, mouseY, width, height);
	}

	@Override
	public void onClose() {
		minecraft.gui.setScreen(parent);
	}

	@Override
	public boolean isPauseScreen() {
		return false;
	}

	@Override
	public boolean mouseClicked(final MouseButtonEvent event, final boolean doubleClick) {
		return panel.mouseClicked(event.x(), event.y(), event.button()) || super.mouseClicked(event, doubleClick);
	}

	@Override
	public boolean mouseDragged(final MouseButtonEvent event, final double dragX, final double dragY) {
		return panel.mouseDragged(event.x(), event.y()) || super.mouseDragged(event, dragX, dragY);
	}

	@Override
	public boolean mouseReleased(final MouseButtonEvent event) {
		return panel.mouseReleased() || super.mouseReleased(event);
	}

	@Override
	public boolean mouseScrolled(final double mouseX, final double mouseY, final double scrollX, final double scrollY) {
		return panel.mouseScrolled(mouseX, mouseY, scrollY) || super.mouseScrolled(mouseX, mouseY, scrollX, scrollY);
	}

	@Override
	public boolean keyPressed(final KeyEvent event) {
		return panel.keyPressed(event.key()) || super.keyPressed(event);
	}

	@Override
	public boolean charTyped(final CharacterEvent event) {
		return panel.charTyped(event.codepoint()) || super.charTyped(event);
	}

	private record ExtractorGfx(GuiGraphicsExtractor graphics) implements Gfx {
		@Override
		public void fill(final int x1, final int y1, final int x2, final int y2, final int color) {
			graphics.fill(x1, y1, x2, y2, color);
		}

		@Override
		public void text(final String text, final int x, final int y, final int color, final boolean shadow) {
			graphics.text(Minecraft.getInstance().font, text, x, y, color, shadow);
		}

		@Override
		public void item(final ItemStack stack, final int x, final int y) {
			graphics.item(stack, x, y);
		}

		@Override
		public void clip(final int x1, final int y1, final int x2, final int y2) {
			graphics.enableScissor(x1, y1, x2, y2);
		}

		@Override
		public void endClip() {
			graphics.disableScissor();
		}
	}
}
