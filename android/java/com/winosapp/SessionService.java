package com.winosapp;

import android.app.Notification;
import android.app.NotificationManager;
import android.app.PendingIntent;
import android.app.Service;
import android.content.Intent;
import android.os.IBinder;

/** Keeps the process alive while a Windows app is open. */
public class SessionService extends Service {
    private static final String CHANNEL = "session";

    @Override public IBinder onBind(Intent i) { return null; }

    @Override public int onStartCommand(Intent intent, int flags, int id) {
        String title = intent == null ? "" : intent.getStringExtra("title");
        startForeground(1, notification(title == null ? "" : title));
        return START_NOT_STICKY;
    }
    @Override public void onTaskRemoved(Intent root) {
        // Swiped away: let Wine save and stop instead of leaving programs behind.
        Native.event(Native.CLOSE_SESSION, 0, 0, 0, 0);
        stopSelf();
    }
    private Notification notification(String title) {
        PendingIntent open = PendingIntent.getActivity(this, 0, new Intent(this, MainActivity.class), Compat.IMMUTABLE);
        Notification.Builder b = new Notification.Builder(this).setSmallIcon(R.drawable.ic_status).setColor(0xFF0B4D9C)
            .setContentTitle(title).setContentText("Windows app is open").setContentIntent(open).setOngoing(true);
        NotificationManager m = (NotificationManager) getSystemService(NOTIFICATION_SERVICE);
        Compat.channel(m, b, CHANNEL, "Open apps");
        return b.build();
    }
}
