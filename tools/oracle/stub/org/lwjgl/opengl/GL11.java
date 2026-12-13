package org.lwjgl.opengl;

import java.nio.ByteBuffer;
import java.nio.FloatBuffer;

/**
 * No-op GL11 stub for the native mob-model geometry oracle (ENTITIES-002-C01).
 *
 * Only the methods actually reached by ps/nw/ge during a ModelBase render are
 * implemented. There is no LWJGL native, window, X11, GPU or OpenGL context.
 * glDrawArrays calls are counted so the oracle can derive the native rendered
 * mask of a ModelRenderer without a manual part list.
 */
public final class GL11 {
    private static int drawArraysCalls;
    private static int drawArraysVertices;
    private static int nextListId = 1;

    private GL11() {
    }

    public static void resetCounters() {
        drawArraysCalls = 0;
        drawArraysVertices = 0;
    }

    public static int drawArraysCalls() {
        return drawArraysCalls;
    }

    public static int drawArraysVertices() {
        return drawArraysVertices;
    }

    public static void glPushMatrix() {
    }

    public static void glPopMatrix() {
    }

    public static void glTranslatef(float x, float y, float z) {
    }

    public static void glRotatef(float angle, float x, float y, float z) {
    }

    public static void glCallList(int list) {
    }

    public static int glGenLists(int range) {
        int id = nextListId;
        nextListId += Math.max(range, 1);
        return id;
    }

    public static void glNewList(int list, int mode) {
    }

    public static void glEndList() {
    }

    public static void glEnableClientState(int capability) {
    }

    public static void glDisableClientState(int capability) {
    }

    public static void glTexCoordPointer(int size, int type, FloatBuffer pointer) {
    }

    public static void glNormalPointer(int type, ByteBuffer pointer) {
    }

    public static void glVertexPointer(int size, int type, FloatBuffer pointer) {
    }

    public static void glDrawArrays(int mode, int first, int count) {
        drawArraysCalls++;
        drawArraysVertices += count;
    }
}
