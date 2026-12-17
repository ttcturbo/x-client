package com.xclienthud.particles;

import net.minecraft.world.item.ItemStack;

/** The few drawing calls the editor needs. Colors are ARGB, e.g. 0xFFFFFFFF for white. */
public interface Gfx {
	void fill(int x1, int y1, int x2, int y2, int color);

	void text(String text, int x, int y, int color, boolean shadow);

	void item(ItemStack stack, int x, int y);

	/** Only draw inside this box until {@link #endClip()}. */
	void clip(int x1, int y1, int x2, int y2);

	void endClip();
}
