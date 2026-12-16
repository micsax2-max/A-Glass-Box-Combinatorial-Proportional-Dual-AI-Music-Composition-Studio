package com.wuerfel.composer;

import android.app.Activity;
import android.content.res.AssetManager;
import android.graphics.Color;
import android.os.Bundle;
import android.os.Environment;
import android.util.Base64;
import android.view.View;
import android.view.Window;
import android.view.WindowManager;
import android.webkit.JavascriptInterface;
import android.webkit.WebChromeClient;
import android.webkit.WebSettings;
import android.webkit.WebView;
import android.webkit.WebViewClient;
import android.widget.Toast;

import java.io.ByteArrayOutputStream;
import java.io.File;
import java.io.FileOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.net.InetAddress;
import java.net.ServerSocket;
import java.net.Socket;
import java.nio.charset.StandardCharsets;

public class MainActivity extends Activity {
    private WebView webView;
    private ServerSocket serverSocket;
    private volatile boolean serverRunning = false;

    @Override
    protected void onCreate(Bundle savedInstanceState) {
        super.onCreate(savedInstanceState);

        requestWindowFeature(Window.FEATURE_NO_TITLE);
        getWindow().setFlags(
            WindowManager.LayoutParams.FLAG_FULLSCREEN,
            WindowManager.LayoutParams.FLAG_FULLSCREEN
        );
        getWindow().getDecorView().setBackgroundColor(Color.parseColor("#14161C"));

        int port = startAssetServer();

        webView = new WebView(this);
        webView.setBackgroundColor(Color.parseColor("#14161C"));
        webView.setLayerType(View.LAYER_TYPE_HARDWARE, null);

        WebSettings settings = webView.getSettings();
        settings.setJavaScriptEnabled(true);
        settings.setDomStorageEnabled(true);
        settings.setMediaPlaybackRequiresUserGesture(false);
        settings.setUseWideViewPort(true);
        settings.setLoadWithOverviewMode(true);
        settings.setSupportZoom(false);
        settings.setBuiltInZoomControls(false);

        webView.setWebViewClient(new WebViewClient());
        webView.setWebChromeClient(new WebChromeClient());
        webView.addJavascriptInterface(new AndroidMidiBridge(), "WuerfelAndroid");

        setContentView(webView);

        if (port > 0) {
            webView.loadUrl("http://127.0.0.1:" + port + "/index.html");
        } else {
            webView.loadData(
                "<html><body style='background:#14161c;color:#fff;font-family:sans-serif;padding:24px'>"
                + "<h2>Wuerfel failed to start local asset server.</h2></body></html>",
                "text/html",
                "UTF-8"
            );
        }
    }

    private class AndroidMidiBridge {
        @JavascriptInterface
        public String saveMidiBase64(String filename, String base64Data) {
            try {
                byte[] bytes = Base64.decode(base64Data, Base64.DEFAULT);
                String safeName = filename.replaceAll("[^a-zA-Z0-9._-]", "_");
                if (!safeName.toLowerCase().endsWith(".mid")) {
                    safeName += ".mid";
                }
                File dir = Environment.getExternalStoragePublicDirectory(Environment.DIRECTORY_DOWNLOADS);
                if (dir == null || (!dir.exists() && !dir.mkdirs()) || !dir.canWrite()) {
                    dir = getExternalFilesDir(Environment.DIRECTORY_DOWNLOADS);
                    if (dir != null && !dir.exists()) {
                        dir.mkdirs();
                    }
                }
                if (dir == null) {
                    dir = getFilesDir();
                }
                File outFile = new File(dir, safeName);
                try (FileOutputStream fos = new FileOutputStream(outFile)) {
                    fos.write(bytes);
                }
                final String savedPath = outFile.getAbsolutePath();
                runOnUiThread(() ->
                    Toast.makeText(MainActivity.this, "Saved MIDI: " + savedPath, Toast.LENGTH_LONG).show()
                );
                return savedPath;
            } catch (Exception e) {
                final String msg = "Save failed: " + e.getMessage();
                runOnUiThread(() ->
                    Toast.makeText(MainActivity.this, msg, Toast.LENGTH_LONG).show()
                );
                return "";
            }
        }
    }

    private int startAssetServer() {
        try {
            serverSocket = new ServerSocket(0, 16, InetAddress.getByName("127.0.0.1"));
            int port = serverSocket.getLocalPort();
            serverRunning = true;
            final AssetManager assets = getAssets();

            Thread t = new Thread(() -> {
                while (serverRunning) {
                    try {
                        Socket client = serverSocket.accept();
                        new Thread(() -> handleClient(client, assets)).start();
                    } catch (IOException ignored) {
                        if (!serverRunning) break;
                    }
                }
            }, "wuerfel-asset-http");
            t.setDaemon(true);
            t.start();
            return port;
        } catch (IOException e) {
            return -1;
        }
    }

    private void handleClient(Socket client, AssetManager assets) {
        try (Socket s = client;
             InputStream in = s.getInputStream();
             OutputStream out = s.getOutputStream()) {

            byte[] reqBuf = new byte[2048];
            int n = in.read(reqBuf);
            if (n <= 0) return;

            String req = new String(reqBuf, 0, n, StandardCharsets.UTF_8);
            String firstLine = req.split("\r\n")[0];
            String[] parts = firstLine.split(" ");
            String path = parts.length >= 2 ? parts[1] : "/index.html";
            int qIdx = path.indexOf('?');
            if (qIdx >= 0) path = path.substring(0, qIdx);
            if (path.equals("/") || path.isEmpty()) path = "/index.html";
            while (path.startsWith("/")) path = path.substring(1);

            byte[] body;
            try (InputStream assetIn = assets.open("web/" + path)) {
                ByteArrayOutputStream bos = new ByteArrayOutputStream();
                byte[] buf = new byte[16384];
                int r;
                while ((r = assetIn.read(buf)) != -1) {
                    bos.write(buf, 0, r);
                }
                body = bos.toByteArray();
            } catch (IOException notFound) {
                byte[] nf = "Not Found".getBytes(StandardCharsets.UTF_8);
                String hdr = "HTTP/1.1 404 Not Found\r\nContent-Length: " + nf.length + "\r\nConnection: close\r\n\r\n";
                out.write(hdr.getBytes(StandardCharsets.UTF_8));
                out.write(nf);
                out.flush();
                return;
            }

            String mime = guessMime(path);
            String header = "HTTP/1.1 200 OK\r\n"
                + "Content-Type: " + mime + "\r\n"
                + "Content-Length: " + body.length + "\r\n"
                + "Cache-Control: no-cache\r\n"
                + "Connection: close\r\n\r\n";
            out.write(header.getBytes(StandardCharsets.UTF_8));
            out.write(body);
            out.flush();
        } catch (IOException ignored) {
        }
    }

    private String guessMime(String path) {
        if (path.endsWith(".html")) return "text/html; charset=utf-8";
        if (path.endsWith(".js") || path.endsWith(".mjs")) return "application/javascript; charset=utf-8";
        if (path.endsWith(".wasm")) return "application/wasm";
        if (path.endsWith(".css")) return "text/css; charset=utf-8";
        if (path.endsWith(".png")) return "image/png";
        return "application/octet-stream";
    }

    @Override
    protected void onDestroy() {
        serverRunning = false;
        if (serverSocket != null) {
            try { serverSocket.close(); } catch (IOException ignored) {}
        }
        if (webView != null) {
            webView.destroy();
        }
        super.onDestroy();
    }
}
