package de.taymaerz.selectiontoolbar;

import android.content.Context;
import android.content.res.ColorStateList;
import android.graphics.Rect;
import android.graphics.Region;
import android.graphics.drawable.GradientDrawable;
import android.graphics.drawable.RippleDrawable;
import android.hardware.display.DisplayManager;
import android.service.selectiontoolbar.SelectionToolbarRenderService;
import android.util.SparseArray;
import android.util.TypedValue;
import android.view.Display;
import android.view.Gravity;
import android.view.SurfaceControlViewHost;
import android.view.View;
import android.view.selectiontoolbar.ShowInfo;
import android.view.selectiontoolbar.ToolbarMenuItem;
import android.view.selectiontoolbar.WidgetInfo;
import android.widget.HorizontalScrollView;
import android.widget.ImageView;
import android.widget.LinearLayout;
import android.widget.TextView;

/**
 * The text selection toolbar for every app. The app sends its menu and the selection's
 * place on screen (ShowInfo); this draws the bar into a surface the app embeds (WidgetInfo)
 * and reports taps back by item index. Every call arrives on the base class's one thread.
 */
public final class ToolbarService extends SelectionToolbarRenderService {
    private static final int BG = 0xff161618, LINE = 0xff2c2c30, TEXT = 0xfff2f2f2, ORANGE = 0xffff7a1a;

    private final SparseArray<Bar> bars = new SparseArray<>();  // by the app's uid

    @Override
    public void onShow(int uid, ShowInfo info, RemoteCallbackWrapper callback) {
        Bar bar = bars.get(uid);
        if (bar != null && bar.host != info.hostInputToken) {
            bar.release();
            bar = null;
        }
        if (bar == null) {
            bar = new Bar(uid, info.hostInputToken);
            bars.put(uid, bar);
        }
        bar.show(info, callback);
    }

    @Override
    public void onHide(int uid) {
        Bar bar = bars.get(uid);
        if (bar != null) bar.callback.onInvisible();  // the app dismisses its popup on this
    }

    @Override
    public void onDismiss(int uid) {
        Bar bar = bars.get(uid);
        if (bar == null) return;
        bar.callback.onInvisible();
        bar.release();
        bars.remove(uid);
    }

    @Override
    public void onUidDied(int uid) {
        Bar bar = bars.get(uid);
        if (bar == null) return;
        bar.release();
        bars.remove(uid);
    }

    private final class Bar {
        final int uid;
        final android.os.IBinder host;
        final Context context;
        SurfaceControlViewHost surface;
        RemoteCallbackWrapper callback;
        View content;
        int width, height;

        Bar(int uid, android.os.IBinder host) {
            this.uid = uid;
            this.host = host;
            Display display = getSystemService(DisplayManager.class).getDisplay(Display.DEFAULT_DISPLAY);
            context = createDisplayContext(display);
        }

        int dp(float v) {
            return Math.round(TypedValue.applyDimension(TypedValue.COMPLEX_UNIT_DIP, v,
                    context.getResources().getDisplayMetrics()));
        }

        void show(ShowInfo info, RemoteCallbackWrapper cb) {
            callback = cb;
            Rect port = info.viewPortOnScreen, sel = info.contentRect;
            int margin = dp(8), maxWidth = Math.max(dp(120), port.width() - 2 * margin);
            if (content == null || info.layoutRequired) {
                content = build(info);
                content.measure(View.MeasureSpec.makeMeasureSpec(maxWidth, View.MeasureSpec.AT_MOST),
                        View.MeasureSpec.makeMeasureSpec(0, View.MeasureSpec.UNSPECIFIED));
                width = content.getMeasuredWidth();
                height = content.getMeasuredHeight();
                if (surface == null) {
                    surface = new SurfaceControlViewHost(context, context.getDisplay(), host);
                }
                surface.setView(content, width, height);
            }
            // Above the selection if it fits, else below it (the app's rect already
            // includes the handles), else at the top of the window.
            int x = Math.max(port.left + margin, Math.min(sel.centerX() - width / 2, port.right - margin - width));
            int y = sel.top - margin - height;
            if (y < port.top) y = sel.bottom + margin;
            if (y + height > port.bottom) y = port.top + margin;
            WidgetInfo out = new WidgetInfo();
            out.sequenceNumber = info.sequenceNumber;
            out.contentRect = new Rect(x, y, x + width, y + height);
            out.touchableRegion = new Region(0, 0, width, height);
            out.surfacePackage = surface.getSurfacePackage();
            cb.onShown(out);
        }

        View build(ShowInfo info) {
            LinearLayout row = new LinearLayout(context);
            row.setOrientation(LinearLayout.HORIZONTAL);
            for (ToolbarMenuItem item : info.menuItems) row.addView(button(item));
            HorizontalScrollView scroll = new HorizontalScrollView(context);
            scroll.setHorizontalScrollBarEnabled(false);
            GradientDrawable bg = new GradientDrawable();
            bg.setColor(BG);
            bg.setCornerRadius(dp(22));
            bg.setStroke(Math.max(1, dp(1)), LINE);
            scroll.setBackground(bg);
            scroll.setClipToOutline(true);
            scroll.addView(row);
            return scroll;
        }

        View button(ToolbarMenuItem item) {
            View v;
            boolean paste = item.itemId == android.R.id.paste || item.itemId == android.R.id.pasteAsPlainText;
            if (item.title != null && item.title.length() > 0) {
                TextView t = new TextView(context);
                t.setText(item.title);
                t.setTextColor(paste ? ORANGE : TEXT);
                t.setTextSize(TypedValue.COMPLEX_UNIT_SP, 15);
                t.setSingleLine(true);
                t.setGravity(Gravity.CENTER);
                t.setPadding(dp(16), 0, dp(16), 0);
                v = t;
            } else {
                ImageView i = new ImageView(context);
                if (item.icon != null) i.setImageIcon(item.icon);
                i.setImageTintList(ColorStateList.valueOf(TEXT));
                i.setPadding(dp(12), dp(10), dp(12), dp(10));
                v = i;
            }
            v.setMinimumWidth(dp(48));
            v.setLayoutParams(new LinearLayout.LayoutParams(LinearLayout.LayoutParams.WRAP_CONTENT, dp(46)));
            v.setBackground(new RippleDrawable(ColorStateList.valueOf(0x55ff7a1a), null, null));
            CharSequence desc = item.contentDescription != null ? item.contentDescription : item.title;
            v.setContentDescription(desc);
            if (item.tooltipText != null) v.setTooltipText(item.tooltipText);
            final int index = item.itemIndex;
            // No lambdas: android.jar has no LambdaMetafactory for javac.
            v.setOnClickListener(new View.OnClickListener() {
                @Override
                public void onClick(View x) {
                    if (paste) onPasteAction(uid);  // the system lets this app read the clipboard
                    callback.onMenuItemClicked(index);
                }
            });
            return v;
        }

        void release() {
            if (surface != null) surface.release();
            surface = null;
            content = null;
        }
    }
}
