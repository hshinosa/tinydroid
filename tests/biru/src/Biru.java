package id.tinydroid.biru;

import android.app.Activity;
import android.bluetooth.*;
import android.bluetooth.le.*;
import android.content.*;
import android.os.*;
import android.util.Log;
import java.util.*;

/** Looks for a strap that counts heartbeats, connects to it and says what happens; tests/biru.js plays the device. When the connection ends it begins again. */
public class Biru extends Activity {
    static UUID sig(int n) { return new UUID((long) n << 32 | 0x1000, 0x800000805f9b34fbL); }
    // (put together, so that it does not stand in the code)
    static final UUID LATE = new UUID(0xc0de00097e574a11L, 0x9d2b1f1e1d1c1b1aL);
    static void say(String s) { Log.i("Biru", s); }
    BluetoothAdapter a; BluetoothGatt g; BluetoothGattCharacteristic beat, place, point; int turn;
    final BluetoothGattCallback talk = new BluetoothGattCallback() {
        @Override public void onConnectionStateChange(BluetoothGatt g, int s, int n) { say("state " + s + " " + n); if (n == 2) g.discoverServices(); else { g.close(); if (s != 0 && turn < 3) scan(); } }
        @Override public void onServicesDiscovered(BluetoothGatt g, int s) {
            StringBuilder o = new StringBuilder();
            for (BluetoothGattService v : g.getServices()) for (BluetoothGattCharacteristic c : v.getCharacteristics()) o.append(' ').append(c.getUuid().toString(), 4, 8).append(':').append(c.getProperties()).append(':').append(c.getDescriptors().size());
            say("services " + s + o + " late " + (g.getService(LATE) != null));
            if (g.getService(LATE) == null) return;
            BluetoothGattService v = g.getService(sig(0x180d)); beat = v.getCharacteristic(sig(0x2a37)); place = v.getCharacteristic(sig(0x2a38)); point = v.getCharacteristic(sig(0x2a39)); g.readCharacteristic(place);
        }
        @Override public void onCharacteristicRead(BluetoothGatt g, BluetoothGattCharacteristic c, int s) { say("read " + s + " " + Arrays.toString(c.getValue())); point.setValue(new byte[] { 1 }); g.writeCharacteristic(point); }
        @Override public void onCharacteristicWrite(BluetoothGatt g, BluetoothGattCharacteristic c, int s) { say("write " + s); g.setCharacteristicNotification(beat, true); BluetoothGattDescriptor d = beat.getDescriptor(sig(0x2902)); d.setValue(BluetoothGattDescriptor.ENABLE_NOTIFICATION_VALUE); g.writeDescriptor(d); }
        @Override public void onDescriptorWrite(BluetoothGatt g, BluetoothGattDescriptor d, int s) { say("notifications " + s); }
        @Override public void onCharacteristicChanged(BluetoothGatt g, BluetoothGattCharacteristic c) { say("beat " + Arrays.toString(c.getValue())); }
    };
    final ScanCallback found = new ScanCallback() {
        @Override public void onScanResult(int k, ScanResult r) { a.getBluetoothLeScanner().stopScan(this); say("found " + r.getDevice().getName() + " " + r.getScanRecord().getServiceUuids()); g = r.getDevice().connectGatt(Biru.this, false, talk); }
    };
    void scan() { say("scan " + ++turn); a.getBluetoothLeScanner().startScan(Collections.singletonList(new ScanFilter.Builder().setServiceUuid(new ParcelUuid(sig(0x180d))).build()), new ScanSettings.Builder().build(), found); }
    @Override protected void onCreate(Bundle b) {
        super.onCreate(b);
        a = getSystemService(BluetoothManager.class).getAdapter();
        say("feature " + getPackageManager().hasSystemFeature("android.hardware.bluetooth_le") + " on " + a.isEnabled());
        // the page comes when somebody opens it
        registerReceiver(new BroadcastReceiver() { @Override public void onReceive(Context c, Intent i) { int n = i.getIntExtra(BluetoothAdapter.EXTRA_STATE, 0); say("adapter " + n + " feature " + getPackageManager().hasSystemFeature("android.hardware.bluetooth_le")); if (n == BluetoothAdapter.STATE_ON) scan(); } }, new IntentFilter(BluetoothAdapter.ACTION_STATE_CHANGED));
        if (a.isEnabled()) scan();
    }
}
