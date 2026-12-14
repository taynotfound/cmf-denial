// Compile-time stand-in for the hidden framework class (Android 17, Droidloom); not packaged.
package android.view.selectiontoolbar;

import android.graphics.drawable.Icon;

public final class ToolbarMenuItem {
    public static final int PRIORITY_UNKNOWN = 0;
    public static final int PRIORITY_PRIMARY = 1;
    public static final int PRIORITY_OVERFLOW = 2;
    public CharSequence contentDescription;
    public int groupId;
    public Icon icon;
    public int itemId;
    public int itemIndex;
    public int priority;
    public CharSequence title;
    public CharSequence tooltipText;
}
