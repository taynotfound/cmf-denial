package dev.tetris.reply;

import android.app.Notification;
import android.app.RemoteInput;
import android.content.pm.PackageManager;
import android.os.Bundle;
import android.service.notification.NotificationListenerService;
import android.service.notification.StatusBarNotification;
import java.io.File;
import java.io.FileOutputStream;
import java.nio.charset.StandardCharsets;
import org.json.JSONArray;
import org.json.JSONObject;

/** Keeps files/replyable.json: every shown notification with a free-text reply field. */
public class ReplyListener extends NotificationListenerService {
    static ReplyListener instance;

    @Override public void onListenerConnected() { instance = this; write(); }
    @Override public void onListenerDisconnected() { instance = null; }
    @Override public void onNotificationPosted(StatusBarNotification sbn) { write(); }
    @Override public void onNotificationRemoved(StatusBarNotification sbn) { write(); }

    /** The first action whose reply field takes free text, or null. */
    static Notification.Action replyAction(Notification n) {
        if (n.actions == null) return null;
        Notification.Action fallback = null;
        for (Notification.Action a : n.actions) {
            RemoteInput[] inputs = a.getRemoteInputs();
            if (a.actionIntent == null || inputs == null) continue;
            for (RemoteInput r : inputs) {
                if (!r.getAllowFreeFormInput()) continue;
                if (a.getSemanticAction() == Notification.Action.SEMANTIC_ACTION_REPLY) return a;
                if (fallback == null) fallback = a;
            }
        }
        return fallback;
    }

    static String str(Bundle b, String key) {
        CharSequence c = b.getCharSequence(key);
        return c == null ? "" : c.toString();
    }

    void write() {
        try {
            JSONArray out = new JSONArray();
            StatusBarNotification[] active = getActiveNotifications();
            PackageManager pm = getPackageManager();
            for (StatusBarNotification sbn : active == null ? new StatusBarNotification[0] : active) {
                Notification n = sbn.getNotification();
                if (replyAction(n) == null) continue;
                String label = sbn.getPackageName();
                try {
                    label = pm.getApplicationLabel(pm.getApplicationInfo(sbn.getPackageName(), 0)).toString();
                } catch (PackageManager.NameNotFoundException ignored) {
                }
                out.put(new JSONObject()
                        .put("key", sbn.getKey())
                        .put("package", sbn.getPackageName())
                        .put("app", label)
                        .put("title", str(n.extras, Notification.EXTRA_TITLE))
                        .put("conversation", str(n.extras, Notification.EXTRA_CONVERSATION_TITLE)));
            }
            File dir = getFilesDir();
            File tmp = new File(dir, "replyable.json.tmp");
            try (FileOutputStream f = new FileOutputStream(tmp)) {
                f.write(out.toString().getBytes(StandardCharsets.UTF_8));
            }
            tmp.setReadable(true, false);
            tmp.renameTo(new File(dir, "replyable.json"));
        } catch (Exception e) {
            android.util.Log.w("TetrisReply", "write", e);
        }
    }
}
