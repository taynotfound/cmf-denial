// Compile-time stand-in for the hidden framework class (Android 17, Droidloom); not packaged.
package android.service.selectiontoolbar;

import android.app.Service;
import android.content.Intent;
import android.os.IBinder;
import android.view.selectiontoolbar.ShowInfo;
import android.view.selectiontoolbar.WidgetInfo;

public abstract class SelectionToolbarRenderService extends Service {
    public static final String SERVICE_INTERFACE = "android.service.selectiontoolbar.SelectionToolbarRenderService";
    public IBinder onBind(Intent intent) { throw new RuntimeException("stub"); }
    public abstract void onShow(int callingUid, ShowInfo showInfo, RemoteCallbackWrapper callback);
    public abstract void onHide(int callingUid);
    public abstract void onDismiss(int callingUid);
    public abstract void onUidDied(int callingUid);
    protected void onPasteAction(int callingUid) { throw new RuntimeException("stub"); }
    protected void transferTouch(IBinder source, IBinder target) { throw new RuntimeException("stub"); }

    public static final class RemoteCallbackWrapper {
        public void onShown(WidgetInfo info) { throw new RuntimeException("stub"); }
        public void onWidgetUpdated(WidgetInfo info) { throw new RuntimeException("stub"); }
        public void onMenuItemClicked(int itemIndex) { throw new RuntimeException("stub"); }
        public void onInvisible() { throw new RuntimeException("stub"); }
    }
}
