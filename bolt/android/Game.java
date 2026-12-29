package boltberry.player;

import android.app.Activity;
import android.graphics.Color;
import android.os.Build;
import android.os.Bundle;
import android.view.View;
import android.view.WindowInsets;
import android.view.WindowInsetsController;
import android.view.WindowManager;
import android.webkit.RenderProcessGoneDetail;
import android.webkit.WebResourceRequest;
import android.webkit.WebResourceResponse;
import android.webkit.WebSettings;
import android.webkit.WebView;
import android.webkit.WebViewClient;
import java.io.ByteArrayInputStream;
import java.io.IOException;

/** The whole app: one window that shows assets/game.html, the same page that a browser gets. */
public final class Game extends Activity {
    /** Nobody is asked for this address. The page only needs one, to save something and to use the graphics card. */
    private static final String HOST = "game.localhost";
    private WebView view;

    @Override
    protected void onCreate(Bundle old) {
        super.onCreate(old);
        getWindow().addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);
        if (Build.VERSION.SDK_INT >= 28) {
            WindowManager.LayoutParams all = getWindow().getAttributes();
            all.layoutInDisplayCutoutMode = WindowManager.LayoutParams.LAYOUT_IN_DISPLAY_CUTOUT_MODE_SHORT_EDGES;
            getWindow().setAttributes(all);
        }
        begin();
    }

    private void begin() {
        view = new WebView(this);
        view.setBackgroundColor(Color.BLACK);
        view.setOverScrollMode(View.OVER_SCROLL_NEVER);
        view.setHapticFeedbackEnabled(false);
        WebSettings can = view.getSettings();
        can.setJavaScriptEnabled(true);
        can.setDomStorageEnabled(true);
        can.setMediaPlaybackRequiresUserGesture(false);
        can.setAllowFileAccess(false);
        can.setAllowContentAccess(false);
        can.setTextZoom(100);
        view.setWebViewClient(new Client());
        setContentView(view);
        view.requestFocus();
        view.loadUrl("https://" + HOST + "/");
    }

    private final class Client extends WebViewClient {
        @Override
        public WebResourceResponse shouldInterceptRequest(WebView view, WebResourceRequest wanted) {
            if (HOST.equals(wanted.getUrl().getHost()) && "/".equals(wanted.getUrl().getPath())) {
                try {
                    return new WebResourceResponse("text/html", "utf-8", getAssets().open("game.html"));
                } catch (IOException e) {
                    // Then there is nothing to show.
                }
            }
            return new WebResourceResponse("text/plain", "utf-8", 404, "Not here", null, new ByteArrayInputStream(new byte[0]));
        }

        @Override
        public boolean shouldOverrideUrlLoading(WebView view, WebResourceRequest wanted) {
            return !HOST.equals(wanted.getUrl().getHost());
        }

        /** The system took the memory away. Without this the app would stop. */
        @Override
        public boolean onRenderProcessGone(WebView gone, RenderProcessGoneDetail why) {
            gone.destroy();
            begin();
            return true;
        }
    }

    @Override
    public void onWindowFocusChanged(boolean here) {
        super.onWindowFocusChanged(here);
        if (here) {
            hideBars();
        }
    }

    @SuppressWarnings("deprecation")
    private void hideBars() {
        if (Build.VERSION.SDK_INT >= 30) {
            WindowInsetsController bars = getWindow().getInsetsController();
            if (bars != null) {
                bars.setSystemBarsBehavior(WindowInsetsController.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE);
                bars.hide(WindowInsets.Type.systemBars());
            }
        } else {
            getWindow().getDecorView().setSystemUiVisibility(View.SYSTEM_UI_FLAG_IMMERSIVE_STICKY | View.SYSTEM_UI_FLAG_HIDE_NAVIGATION
                | View.SYSTEM_UI_FLAG_FULLSCREEN | View.SYSTEM_UI_FLAG_LAYOUT_STABLE | View.SYSTEM_UI_FLAG_LAYOUT_HIDE_NAVIGATION
                | View.SYSTEM_UI_FLAG_LAYOUT_FULLSCREEN);
        }
    }

    @Override
    protected void onPause() {
        super.onPause();
        // Also stops the music.
        view.onPause();
        view.pauseTimers();
    }

    @Override
    protected void onResume() {
        super.onResume();
        view.resumeTimers();
        view.onResume();
    }

    @Override
    protected void onDestroy() {
        view.destroy();
        super.onDestroy();
    }

    /** The game stays as it is, and goes on when somebody comes back. */
    @SuppressWarnings("deprecation")
    @Override
    public void onBackPressed() {
        moveTaskToBack(true);
    }
}
