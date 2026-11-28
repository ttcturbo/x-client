package com.xclienthud;

/**
 * Grows the current thread's stack once, page by page, through Windows' guard page. Java frames
 * touch the stack in order, so every page down to the deepest frame ends up committed, and Windows
 * never takes committed stack back. Native code that later jumps further than one page at a time
 * (shaderc's big frames, the JVM's upcall stack bang) then lands on real memory.
 */
public final class StackPrecommit {
   /** About 1.5 to 4 MB of stack, depending on whether the JIT has compiled touch() yet. */
   private static final int DEPTH = 16000;
   private static final ThreadLocal<Boolean> DONE = ThreadLocal.withInitial(() -> Boolean.FALSE);
   private static volatile long sink;

   private StackPrecommit() {
   }

   public static void ensure() {
      if (DONE.get()) {
         return;
      }
      DONE.set(Boolean.TRUE);
      try {
         sink = touch(0, 1L, 2L, 3L, 4L);
      } catch (StackOverflowError e) {
         // Reached the end of a small stack (-Xss1M): it is all committed now, which is the point.
      }
   }

   private static long touch(int depth, long a, long b, long c, long d) {
      long e = a * 31L + b;
      long f = c ^ d ^ e;
      if (depth >= DEPTH) {
         return f;
      }
      return touch(depth + 1, b, c, d, f) + e;
   }
}
