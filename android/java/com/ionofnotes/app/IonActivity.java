package com.ionofnotes.app;

import android.app.NativeActivity;
import android.content.Context;
import android.graphics.Insets;
import android.os.Build;
import android.os.Bundle;
import android.text.InputType;
import android.view.KeyEvent;
import android.view.View;
import android.view.ViewGroup;
import android.view.WindowInsets;
import android.view.WindowManager;
import android.view.inputmethod.BaseInputConnection;
import android.view.inputmethod.EditorInfo;
import android.view.inputmethod.InputConnection;
import android.view.inputmethod.InputMethodManager;

/**
 * NativeActivity shell that reports Android window safe-area insets to Rust.
 * The NativeActivity itself keeps rendering edge-to-edge; the Rust UI applies
 * these insets so status/navigation bars and cutouts never cover content
 * (spec 0675).
 */
public class IonActivity extends NativeActivity {
    private static volatile int[] contentInsets = new int[] {0, 0, 0, 0};
    private static volatile IonActivity current;
    private volatile View inputView;

    static {
        System.loadLibrary("ion_of_notes");
    }

    private static native void onInsetsChanged(int left, int top, int right, int bottom);
    private static native void onImePreedit(String text);
    private static native void onImeCommit(String text);
    private static native void onImeBackspace();
    private static native void onNativeReady();

    public static View accessibilityHostView() {
        final IonActivity activity = current;
        return activity == null ? null : activity.inputView;
    }

    public static String externalFilesDirFromNative() {
        final IonActivity activity = current;
        if (activity == null) {
            return null;
        }
        java.io.File dir = activity.getExternalFilesDir(null);
        return dir == null ? null : dir.getAbsolutePath();
    }

    public static void showKeyboardFromNative() {
        final IonActivity activity = current;
        if (activity == null) {
            return;
        }
        activity.runOnUiThread(() -> {
            if (activity.inputView != null) {
                activity.inputView.requestFocus();
                InputMethodManager imm = (InputMethodManager)
                    activity.getSystemService(Context.INPUT_METHOD_SERVICE);
                if (imm != null) {
                    imm.showSoftInput(activity.inputView, InputMethodManager.SHOW_IMPLICIT);
                }
            }
        });
    }

    static class IonContentView extends View {
        IonContentView(Context context) {
            super(context);
            setFocusable(true);
            setFocusableInTouchMode(true);
            setImportantForAccessibility(View.IMPORTANT_FOR_ACCESSIBILITY_YES);
        }

        @Override
        public boolean onCheckIsTextEditor() {
            return true;
        }

        @Override
        public InputConnection onCreateInputConnection(EditorInfo outAttrs) {
            outAttrs.inputType = InputType.TYPE_CLASS_TEXT
                | InputType.TYPE_TEXT_FLAG_MULTI_LINE
                | InputType.TYPE_TEXT_FLAG_CAP_SENTENCES;
            outAttrs.imeOptions = EditorInfo.IME_FLAG_NO_EXTRACT_UI | EditorInfo.IME_ACTION_NONE;
            return new IonInputConnection(this);
        }
    }

    static class IonInputConnection extends BaseInputConnection {
        private String composing = "";

        IonInputConnection(View targetView) {
            super(targetView, true);
        }

        @Override
        public boolean commitText(CharSequence text, int newCursorPosition) {
            composing = "";
            if (text != null) {
                onImeCommit(text.toString());
            }
            return true;
        }

        @Override
        public boolean setComposingText(CharSequence text, int newCursorPosition) {
            composing = text == null ? "" : text.toString();
            onImePreedit(composing);
            return true;
        }

        @Override
        public boolean finishComposingText() {
            if (!composing.isEmpty()) {
                String committed = composing;
                composing = "";
                onImeCommit(committed);
            } else {
                onImePreedit("");
            }
            return true;
        }

        @Override
        public boolean deleteSurroundingText(int beforeLength, int afterLength) {
            for (int i = 0; i < beforeLength; i++) {
                onImeBackspace();
            }
            return true;
        }

        @Override
        public boolean sendKeyEvent(KeyEvent event) {
            if (event.getAction() == KeyEvent.ACTION_DOWN) {
                if (event.getKeyCode() == KeyEvent.KEYCODE_DEL) {
                    onImeBackspace();
                    return true;
                }
                if (event.getKeyCode() == KeyEvent.KEYCODE_ENTER) {
                    onImeCommit("\n");
                    return true;
                }
            }
            return super.sendKeyEvent(event);
        }
    }

    @Override
    protected void onCreate(Bundle savedInstanceState) {
        current = this;
        super.onCreate(savedInstanceState);
        getWindow().setSoftInputMode(WindowManager.LayoutParams.SOFT_INPUT_STATE_HIDDEN);
        getWindow().getDecorView().setOnApplyWindowInsetsListener((view, windowInsets) -> {
            updateInsets(windowInsets);
            return windowInsets;
        });
        getWindow().getDecorView().requestApplyInsets();
        installIonContentView();
        onNativeReady();
        WindowInsets rootInsets = getWindow().getDecorView().getRootWindowInsets();
        if (rootInsets != null) {
            updateInsets(rootInsets);
        }
    }

    private void installIonContentView() {
        try {
            View decor = getWindow().getDecorView();
            View contentRoot = decor.findViewById(android.R.id.content);
            if (contentRoot instanceof ViewGroup) {
                ViewGroup content = (ViewGroup) contentRoot;
                IonContentView input = new IonContentView(this);
                content.addView(
                    input,
                    new ViewGroup.LayoutParams(
                        ViewGroup.LayoutParams.MATCH_PARENT,
                        ViewGroup.LayoutParams.MATCH_PARENT));
                inputView = input;
                input.requestFocus();
            }
        } catch (Throwable ignored) {
        }
    }

    @Override
    protected void onDestroy() {
        if (current == this) {
            current = null;
        }
        super.onDestroy();
    }

    private static void updateInsets(WindowInsets windowInsets) {
        int left = 0;
        int top = 0;
        int right = 0;
        int bottom = 0;
        if (Build.VERSION.SDK_INT >= 30) {
            Insets bars = windowInsets.getInsets(
                WindowInsets.Type.systemBars()
                    | WindowInsets.Type.displayCutout()
                    | WindowInsets.Type.ime());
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
