package dev.tetris.reply;

import android.app.Notification;
import android.app.NotificationChannel;
import android.app.NotificationManager;
import android.app.PendingIntent;
import android.app.RemoteInput;
import android.content.BroadcastReceiver;
import android.content.Context;
import android.content.Intent;
import android.os.Bundle;
import android.service.notification.StatusBarNotification;
import android.util.Log;

/**
 * extras key + text: answers that notification's reply field.
 * extra test: posts a notification with a reply field (its answers come back here as "got").
 */
public class ReplyReceiver extends BroadcastReceiver {
    static final String GOT = "dev.tetris.reply.GOT";

    @Override
    public void onReceive(Context context, Intent intent) {
        NotificationManager nm = context.getSystemService(NotificationManager.class);
        nm.createNotificationChannel(new NotificationChannel("test", "Test", NotificationManager.IMPORTANCE_DEFAULT));
        if (GOT.equals(intent.getAction())) {
            Bundle results = RemoteInput.getResultsFromIntent(intent);
            CharSequence text = results == null ? null : results.getCharSequence("reply");
            nm.notify(1, new Notification.Builder(context, "test")
                    .setSmallIcon(android.R.drawable.ic_dialog_info)
                    .setContentTitle("Quick reply test")
                    .setContentText("You replied: " + text)
                    .build());
            return;
        }
        if (intent.getBooleanExtra("test", false)) {
            Intent got = new Intent(context, ReplyReceiver.class).setAction(GOT);
            PendingIntent pi = PendingIntent.getBroadcast(context, 0, got,
                    PendingIntent.FLAG_UPDATE_CURRENT | PendingIntent.FLAG_MUTABLE);
            Notification.Action reply = new Notification.Action.Builder(null, "Reply", pi)
                    .addRemoteInput(new RemoteInput.Builder("reply").setLabel("Reply").build())
                    .setSemanticAction(Notification.Action.SEMANTIC_ACTION_REPLY)
                    .build();
            nm.notify(1, new Notification.Builder(context, "test")
                    .setSmallIcon(android.R.drawable.ic_dialog_info)
                    .setContentTitle("Quick reply test")
                    .setContentText("Answer me from the notification")
                    .addAction(reply)
                    .build());
            return;
        }
        String key = intent.getStringExtra("key");
        String text = intent.getStringExtra("text");
        ReplyListener listener = ReplyListener.instance;
        if (key == null || text == null || listener == null) {
            Log.w("TetrisReply", "no key, text or listener");
            setResultCode(2);
            return;
        }
        StatusBarNotification[] found = listener.getActiveNotifications(new String[] {key});
        if (found == null || found.length == 0) {
            setResultCode(3);
            return;
        }
        Notification.Action action = ReplyListener.replyAction(found[0].getNotification());
        if (action == null) {
            setResultCode(4);
            return;
        }
        Intent fill = new Intent();
        Bundle results = new Bundle();
        for (RemoteInput r : action.getRemoteInputs()) results.putCharSequence(r.getResultKey(), text);
        RemoteInput.addResultsToIntent(action.getRemoteInputs(), fill, results);
        try {
            action.actionIntent.send(context, 0, fill);
            setResultCode(1);
        } catch (PendingIntent.CanceledException e) {
            setResultCode(5);
        }
    }
}
