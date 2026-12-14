// Compile-time stand-in for the hidden framework class (Android 17, Droidloom); not packaged.
package android.view.selectiontoolbar;

import android.graphics.Rect;
import android.graphics.Region;
import android.view.SurfaceControlViewHost;

public final class WidgetInfo {
    public Rect contentRect;
    public int sequenceNumber;
    public SurfaceControlViewHost.SurfacePackage surfacePackage;
    public Region touchableRegion;
}
