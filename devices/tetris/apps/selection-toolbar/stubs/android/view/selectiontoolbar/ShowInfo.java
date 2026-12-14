// Compile-time stand-in for the hidden framework class (Android 17, Droidloom); not packaged.
package android.view.selectiontoolbar;

import android.content.res.Configuration;
import android.graphics.Rect;
import android.os.IBinder;
import java.util.List;

public final class ShowInfo {
    public Configuration configuration;
    public Rect contentRect;
    public IBinder hostInputToken;
    public boolean isLightTheme;
    public boolean layoutRequired;
    public List<ToolbarMenuItem> menuItems;
    public int sequenceNumber;
    public int suggestedWidth;
    public Rect viewPortOnScreen;
}
