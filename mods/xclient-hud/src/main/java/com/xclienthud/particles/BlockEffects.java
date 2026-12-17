package com.xclienthud.particles;

/** Tracks whether a block is spawning its breaking bits right now (see {@code ParticleEditorLevelMixin}). */
public final class BlockEffects {
	private static int depth;

	private BlockEffects() {
	}

	public static void enter() {
		depth++;
	}

	public static void exit() {
		depth = Math.max(0, depth - 1);
	}

	/** Called every tick, in case another mod stopped an effect halfway and exit() never ran. */
	public static void reset() {
		depth = 0;
	}

	public static boolean active() {
		return depth > 0;
	}
}
