package id.tinydroid.debug;

import android.app.Application;
import android.os.Debug;
import android.util.Log;

public class App extends Application {
    @Override public void onCreate() {
        super.onCreate();
        Log.i("Debug", "the app begins, debugger " + Debug.isDebuggerConnected());
    }
}
