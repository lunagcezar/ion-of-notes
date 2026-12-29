package com.ionofnotes.app;

import android.app.NativeActivity;
import android.graphics.Insets;
import android.os.Build;
import android.os.Bundle;
import android.view.WindowInsets;

/**
 * NativeActivity shell that reports Android window safe-area insets to Rust.
 * The NativeActivity itself keeps rendering edge-to-edge; the Rust UI applies
 * these insets so status/navigation bars and cutouts never cover content
 * (spec 0675).
 */
public class IonActivity extends NativeActivity {
    private static volatile int[] contentInsets = new int[] {0, 0, 0, 0};

    static {
        System.loadLibrary("ion_of_notes");
    }

    private static native void onInsetsChanged(int left, int top, int right, int bottom);

    @Override
    protected void onCreate(Bundle savedInstanceState) {
        super.onCreate(savedInstanceState);
        getWindow().getDecorView().setOnApplyWindowInsetsListener((view, windowInsets) -> {
            updateInsets(windowInsets);
            return windowInsets;
        });
        getWindow().getDecorView().requestApplyInsets();
        WindowInsets rootInsets = getWindow().getDecorView().getRootWindowInsets();
        if (rootInsets != null) {
            updateInsets(rootInsets);
        }
    }

    private static void updateInsets(WindowInsets windowInsets) {
        int left = 0;
        int top = 0;
        int right = 0;
        int bottom = 0;
        if (Build.VERSION.SDK_INT >= 30) {
            Insets bars = windowInsets.getInsets(
                WindowInsets.Type.systemBars() | WindowInsets.Type.displayCutout());
            left = bars.left;
            top = bars.top;
            right = bars.right;
            bottom = bars.bottom;
        } else {
            left = windowInsets.getSystemWindowInsetLeft();
            top = windowInsets.getSystemWindowInsetTop();
            right = windowInsets.getSystemWindowInsetRight();
            bottom = windowInsets.getSystemWindowInsetBottom();
        }
        contentInsets = new int[] {left, top, right, bottom};
        onInsetsChanged(left, top, right, bottom);
    }
}
