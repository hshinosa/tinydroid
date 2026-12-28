package id.tinydroid.suite;

import android.Manifest.permission;
import android.app.PendingIntent;
import android.bluetooth.*;
import android.bluetooth.le.*;
import android.companion.*;
import android.content.*;
import android.os.*;
import java.io.IOException;
import java.util.*;
import java.util.concurrent.*;

/** Bluetooth Low Energy: a strap that counts heartbeats, chosen as soon as somebody looks for it (host/src/senses.rs). */
class Gigi {
    static void eq(Object a, Object b) { Suite.eq(a, b); }
    static UUID sig(int n) { return new UUID((long) n << 32 | 0x1000, 0x800000805f9b34fbL); }
    /** Its own service stands here as a text, and so the browser hears of it; the other one does not, as in an app that puts the number together. */
    static final UUID OWN = UUID.fromString("c0de0001-7e57-4a11-9d2b-1f1e1d1c1b1a"), LATE = new UUID(0xc0de00097e574a11L, 0x9d2b1f1e1d1c1b1aL), ECHO = new UUID(0xc0de00027e574a11L, 0x9d2b1f1e1d1c1b1aL);
    static final String NAME = "Tinydroid Heart";
    static class Found extends ScanCallback {
        final LinkedBlockingQueue<String> got = new LinkedBlockingQueue<>(); ScanResult r;
        @Override public void onScanResult(int k, ScanResult x) { r = x; got.add("one " + k + " " + x.getDevice().getName()); }
        @Override public void onBatchScanResults(List<ScanResult> l) { got.add("all " + l.size()); }
        @Override public void onScanFailed(int e) { got.add("no " + e); }
        String next(int ms) throws InterruptedException { return got.poll(ms, TimeUnit.MILLISECONDS); }
    }
    static class Talk extends BluetoothGattCallback {
        final LinkedBlockingQueue<String> got = new LinkedBlockingQueue<>(), beats = new LinkedBlockingQueue<>(); volatile boolean onMain;
        void say(String s) { onMain |= Looper.myLooper() == Looper.getMainLooper(); got.add(s); }
        @Override public void onConnectionStateChange(BluetoothGatt g, int s, int n) { say("state " + s + " " + n); }
        @Override public void onServicesDiscovered(BluetoothGatt g, int s) { say("services " + s + " " + g.getServices().size()); }
        @Override public void onCharacteristicRead(BluetoothGatt g, BluetoothGattCharacteristic c, int s) { say("read " + s + (s == 0 ? " " + Suite.hex(c.getValue()) : "")); }
        @Override public void onCharacteristicWrite(BluetoothGatt g, BluetoothGattCharacteristic c, int s) { say("write " + s); }
        @Override public void onDescriptorRead(BluetoothGatt g, BluetoothGattDescriptor d, int s) { say("read " + s + (s == 0 ? " " + Suite.hex(d.getValue()) : "")); }
        @Override public void onDescriptorWrite(BluetoothGatt g, BluetoothGattDescriptor d, int s) { say("write " + s); }
        @Override public void onCharacteristicChanged(BluetoothGatt g, BluetoothGattCharacteristic c) { beats.add(Suite.hex(c.getValue())); }
        @Override public void onMtuChanged(BluetoothGatt g, int m, int s) { say("mtu " + m + " " + s); }
        @Override public void onReadRemoteRssi(BluetoothGatt g, int r, int s) { say("rssi " + s); }
        @Override public void onReliableWriteCompleted(BluetoothGatt g, int s) { say("together " + s); }
        String next() throws InterruptedException { return got.poll(5, TimeUnit.SECONDS); }
    }
    static BluetoothAdapter adapter(Suite s) { return s.getSystemService(BluetoothManager.class).getAdapter(); }
    static ScanSettings.Builder fast() { return new ScanSettings.Builder().setScanMode(ScanSettings.SCAN_MODE_LOW_LATENCY); }
    static List<ScanFilter> heart() { return Collections.singletonList(new ScanFilter.Builder().setServiceUuid(new ParcelUuid(sig(0x180d))).build()); }
    static BluetoothDevice device(Suite s) throws Exception { Found f = new Found(); BluetoothLeScanner l = adapter(s).getBluetoothLeScanner(); l.startScan(heart(), fast().build(), f); eq(f.next(5000), "one 1 " + NAME); l.stopScan(f); return f.r.getDevice(); }
    static BluetoothGattCharacteristic of(BluetoothGatt g, UUID s, UUID c) { return g.getService(s).getCharacteristic(c); }
    static String write(BluetoothGatt g, Talk t, BluetoothGattCharacteristic c, int kind, byte... b) throws Exception { c.setWriteType(kind); c.setValue(b); eq(g.writeCharacteristic(c), true); return t.next(); }

    static void all(Suite s) {
        s.sense("Bluetooth, what there is", () -> {
            for (String f : new String[] { "android.hardware.bluetooth_le", "android.hardware.bluetooth", "android.software.companion_device_setup" }) eq(s.getPackageManager().hasSystemFeature(f), true);
            BluetoothAdapter a = adapter(s); eq(a.isEnabled(), true); eq(a.getState(), BluetoothAdapter.STATE_ON); eq(a.getAddress(), "02:00:00:00:00:00"); eq(a.getName(), "Tinydroid"); eq(a.getBondedDevices().size(), 0); eq(a.getScanMode(), BluetoothAdapter.SCAN_MODE_NONE);
            eq(Buku.ask(s, new Intent(s, Buku.Minta.class).putExtra("i", new Intent(BluetoothAdapter.ACTION_REQUEST_ENABLE))), "9 -1"); eq(Buku.ask(s, new Intent(s, Buku.Minta.class).putExtra("i", new Intent(BluetoothAdapter.ACTION_REQUEST_DISCOVERABLE))), "9 0");
            // the classic kind: nobody is near, and nothing can be connected
            BluetoothDevice d = a.getRemoteDevice("00:11:22:AA:BB:CC"); eq(d.getBondState(), BluetoothDevice.BOND_NONE); eq(d.getName(), null); eq(d.createBond(), false);
            BluetoothSocket k = d.createRfcommSocketToServiceRecord(sig(0x1101)); Rekam.fails(IOException.class, () -> { k.connect(); return 0; }); eq(k.isConnected(), false); k.close();
            Rekam.fails(IOException.class, () -> a.listenUsingRfcommWithServiceRecord("x", sig(0x1101)));
            // no advertising, no server
            eq(a.isMultipleAdvertisementSupported(), false); LinkedBlockingQueue<Integer> no = new LinkedBlockingQueue<>();
            a.getBluetoothLeAdvertiser().startAdvertising(new AdvertiseSettings.Builder().build(), new AdvertiseData.Builder().build(), new AdvertiseCallback() { @Override public void onStartFailure(int e) { no.add(e); } @Override public void onStartSuccess(AdvertiseSettings x) { no.add(0); } });
            eq(no.poll(5, TimeUnit.SECONDS), AdvertiseCallback.ADVERTISE_FAILED_FEATURE_UNSUPPORTED);
            long t = System.nanoTime(); eq(s.getSystemService(BluetoothManager.class).openGattServer(s, new BluetoothGattServerCallback() { }), null); Suite.within(t, 3000, "no server");
        });
        s.sense("Bluetooth, a scan", () -> {
            BluetoothLeScanner l = adapter(s).getBluetoothLeScanner();
            if (s.checkSelfPermission(permission.ACCESS_FINE_LOCATION) != 0) {
                // it begins and finds nothing
                Found f = new Found(); l.startScan(f); eq(f.next(400), null); l.stopScan(f); eq(adapter(s).startDiscovery(), false);
                eq(Buku.ask(s, Buku.want(s, permission.ACCESS_FINE_LOCATION), "Allow"), "7[0]");
            }
            Found f = new Found(); l.startScan(heart(), fast().build(), f); eq(f.next(5000), "one 1 " + NAME);
            BluetoothDevice d = f.r.getDevice(); eq(d.getType(), BluetoothDevice.DEVICE_TYPE_LE); eq(BluetoothAdapter.checkBluetoothAddress(d.getAddress()), true);
            // a random address that stays, and a strength that nobody knows
            eq(Integer.parseInt(d.getAddress().substring(0, 2), 16) >> 6, 3); eq(f.r.getRssi(), 127); eq(f.r.isConnectable(), true); eq(f.r.getScanRecord().getDeviceName(), NAME); eq(f.r.getScanRecord().getServiceUuids().toString(), "[" + sig(0x180d) + "]"); eq(f.r.getScanRecord().getBytes().length, 62);
            l.startScan(heart(), fast().build(), f); eq(f.next(1000), "no " + ScanCallback.SCAN_FAILED_ALREADY_STARTED); l.stopScan(f);
            // those that fit and those that do not
            Object[][] kinds = { { new ScanFilter.Builder().setDeviceName(NAME).build(), true }, { new ScanFilter.Builder().setDeviceName("other").build(), false }, { new ScanFilter.Builder().setDeviceAddress(d.getAddress()).build(), true }, { new ScanFilter.Builder().setServiceUuid(new ParcelUuid(sig(0x1809))).build(), false } };
            for (Object[] k : kinds) { Found x = new Found(); l.startScan(Collections.singletonList((ScanFilter) k[0]), fast().build(), x); eq(x.next((boolean) k[1] ? 5000 : 200), (boolean) k[1] ? "one 1 " + NAME : null); if (x.r != null) eq(x.r.getDevice(), d); l.stopScan(x); }
            Found x = new Found(); l.startScan(heart(), fast().setCallbackType(ScanSettings.CALLBACK_TYPE_FIRST_MATCH).build(), x); eq(x.next(5000), "one 2 " + NAME); l.stopScan(x);
            x = new Found(); l.startScan(heart(), fast().setReportDelay(300).build(), x); eq(x.next(5000), "all 1"); l.stopScan(x);
            x = new Found(); l.startScan(heart(), fast().setReportDelay(60000).build(), x); eq(x.next(200), null); l.flushPendingScanResults(x); eq(x.next(5000), "all 1"); l.stopScan(x);
            LinkedBlockingQueue<Intent> sent = new LinkedBlockingQueue<>(); BroadcastReceiver b = new BroadcastReceiver() { @Override public void onReceive(Context c, Intent i) { sent.add(i); } };
            s.registerReceiver(b, new IntentFilter("id.tinydroid.suite.GIGI")); PendingIntent p = PendingIntent.getBroadcast(s, 0, new Intent("id.tinydroid.suite.GIGI").setPackage(s.getPackageName()), 0);
            eq(l.startScan(heart(), fast().build(), p), 0); Intent i = sent.poll(5, TimeUnit.SECONDS); l.stopScan(p); s.unregisterReceiver(b);
            eq(i.<ScanResult>getParcelableArrayListExtra(BluetoothLeScanner.EXTRA_LIST_SCAN_RESULT).get(0).getDevice(), d); eq(i.getIntExtra(BluetoothLeScanner.EXTRA_CALLBACK_TYPE, 0), 1);
            LinkedBlockingQueue<String> old = new LinkedBlockingQueue<>(); BluetoothAdapter.LeScanCallback c = (y, r, m) -> old.add(y.getAddress() + " " + r); eq(adapter(s).startLeScan(new UUID[] { sig(0x180d) }, c), true); eq(old.poll(5, TimeUnit.SECONDS), d.getAddress() + " 127"); adapter(s).stopLeScan(c);
        });
        s.sense("Bluetooth, a connection", () -> {
            BluetoothDevice d = device(s); BluetoothManager m = s.getSystemService(BluetoothManager.class); Talk t = new Talk(); BluetoothGatt g = d.connectGatt(s, false, t); eq(t.next(), "state 0 2");
            eq(m.getConnectionState(d, BluetoothProfile.GATT), BluetoothProfile.STATE_CONNECTED); eq(m.getConnectedDevices(BluetoothProfile.GATT).toString(), "[" + d + "]");
            eq(g.discoverServices(), true); eq(t.next(), "services 0 3");
            BluetoothGattCharacteristic beat = of(g, sig(0x180d), sig(0x2a37)), echo = of(g, OWN, ECHO), point = of(g, sig(0x180d), sig(0x2a39)); eq(beat.getProperties(), BluetoothGattCharacteristic.PROPERTY_NOTIFY); eq(echo.getProperties(), 14); eq(g.getService(sig(0x1812)), null);
            eq(g.readCharacteristic(of(g, sig(0x180d), sig(0x2a38))), true); eq(g.readCharacteristic(of(g, sig(0x180f), sig(0x2a19))), false); eq(t.next(), "read 0 01"); eq(of(g, sig(0x180d), sig(0x2a38)).getIntValue(BluetoothGattCharacteristic.FORMAT_UINT8, 0), 1);
            // with an answer and without, too long, nothing at all
            eq(write(g, t, echo, 2, (byte) 1, (byte) -1), "write 0"); eq(g.readCharacteristic(echo), true); eq(t.next(), "read 0 01ff"); eq(write(g, t, echo, 1, (byte) 7), "write 0"); eq(g.readCharacteristic(echo), true); eq(t.next(), "read 0 07"); eq(write(g, t, echo, 2, new byte[513]), "write 13"); eq(write(g, t, echo, 2), "write 0"); eq(g.readCharacteristic(echo), true); eq(t.next(), "read 0 ");
            eq(g.readDescriptor(echo.getDescriptor(sig(0x2901))), true); eq(t.next(), "read 0 4563686f");
            // what comes by itself comes when both are turned on
            eq(g.setCharacteristicNotification(beat, true), true); eq(t.beats.poll(200, TimeUnit.MILLISECONDS), null); BluetoothGattDescriptor on = beat.getDescriptor(sig(0x2902)); on.setValue(BluetoothGattDescriptor.ENABLE_NOTIFICATION_VALUE); eq(g.writeDescriptor(on), true); eq(t.next(), "write 0");
            for (int i = 0; i < 3; i++) eq(t.beats.poll(5, TimeUnit.SECONDS), String.format("00%02x", 60 + i)); eq(g.readDescriptor(on), true); eq(t.next(), "read 0 0100"); eq(g.setCharacteristicNotification(beat, false), true); t.beats.clear(); Thread.sleep(150); eq(t.beats.size() <= 1, true);
            // the browser says neither how much fits nor how strong it is, and does not write several things as one
            eq(g.requestMtu(512), true); eq(t.next(), "mtu 23 0"); eq(g.readRemoteRssi(), true); eq(t.next(), "rssi 257"); eq(g.beginReliableWrite(), true); eq(write(g, t, echo, 2, (byte) 1), "write 6"); eq(g.executeReliableWrite(), true); eq(t.next(), "together 6");
            // it goes away by itself
            eq(write(g, t, point, 2, (byte) 9), "write 0"); eq(t.next(), "state 8 0"); eq(m.getConnectionState(d, BluetoothProfile.GATT), BluetoothProfile.STATE_DISCONNECTED); eq(g.readCharacteristic(echo), true); eq(t.next(), "read 133");
            eq(g.connect(), true); eq(t.next(), "state 0 2"); g.disconnect(); eq(t.next(), "state 0 0"); g.close(); eq(t.onMain, false);
            // whoever waits for it gets it back
            t = new Talk(); g = d.connectGatt(s, true, t); eq(t.next(), "state 0 2"); eq(g.discoverServices(), true); eq(t.next(), "services 0 3"); eq(write(g, t, of(g, sig(0x180d), sig(0x2a39)), 2, (byte) 9), "write 0"); eq(t.next(), "state 8 0"); eq(t.got.poll(9, TimeUnit.SECONDS), "state 0 2"); g.close();
            // somebody who is not there
            t = new Talk(); g = adapter(s).getRemoteDevice("C0:11:22:AA:BB:CC").connectGatt(s, false, t); eq(t.next(), "state 133 0"); g.close();
        });
        s.sense("Bluetooth, a service that nobody has named", () -> {
            BluetoothDevice d = device(s); Talk t = new Talk(); BluetoothGatt g = d.connectGatt(s, false, t); eq(t.next(), "state 0 2"); g.discoverServices(); eq(t.next(), "services 0 3"); eq(g.getService(LATE), null); eq(g.getService(sig(0x1801)), null);
            // (somebody chooses it again)
            Thread.sleep(200); g.discoverServices(); eq(t.next(), "services 0 4"); eq(g.getService(LATE) != null, true); g.close();
        });
        s.sense("Bluetooth, off and on", () -> {
            BluetoothAdapter a = adapter(s); BluetoothDevice d = device(s); Talk t = new Talk(); BluetoothGatt g = d.connectGatt(s, false, t); eq(t.next(), "state 0 2");
            LinkedBlockingQueue<String> said = new LinkedBlockingQueue<>(); BroadcastReceiver b = new BroadcastReceiver() { @Override public void onReceive(Context c, Intent i) { said.add(i.getIntExtra(BluetoothAdapter.EXTRA_PREVIOUS_STATE, 0) + " " + i.getIntExtra(BluetoothAdapter.EXTRA_STATE, 0) + " " + a.getState()); } };
            s.registerReceiver(b, new IntentFilter(BluetoothAdapter.ACTION_STATE_CHANGED));
            eq(a.disable(), true); eq(t.next(), "state 8 0"); eq(said.poll(5, TimeUnit.SECONDS), "12 13 10"); eq(said.poll(5, TimeUnit.SECONDS), "13 10 10"); eq(a.getBluetoothLeScanner(), null); eq(d.connectGatt(s, false, t), null); g.close();
            eq(a.enable(), true); eq(said.poll(5, TimeUnit.SECONDS), "10 11 12"); eq(said.poll(5, TimeUnit.SECONDS), "11 12 12"); s.unregisterReceiver(b); eq(device(s), d);
        });
        s.sense("Bluetooth, a companion", () -> {
            CompanionDeviceManager m = s.getSystemService(CompanionDeviceManager.class); LinkedBlockingQueue<Object> got = new LinkedBlockingQueue<>(); eq(m.getAssociations().size(), 0);
            s.runOnUiThread(() -> m.associate(new AssociationRequest.Builder().setSingleDevice(true).addDeviceFilter(new BluetoothLeDeviceFilter.Builder().setNamePattern(java.util.regex.Pattern.compile("Tinydroid .*")).build()).build(), new CompanionDeviceManager.Callback() { @Override public void onDeviceFound(IntentSender i) { got.add(i); } @Override public void onFailure(CharSequence e) { got.add(e); } }, null));
            IntentSender i = (IntentSender) got.poll(5, TimeUnit.SECONDS); Buku.Minta.got.clear(); s.runOnUiThread(() -> s.startActivity(new Intent(s, Buku.Minta.class).putExtra("s", i))); eq(Buku.Minta.got.poll(10, TimeUnit.SECONDS), "9 -1");
            ScanResult r = Buku.Minta.back.getParcelableExtra(CompanionDeviceManager.EXTRA_DEVICE); eq(r.getDevice().getName(), NAME); eq(m.getAssociations().toString(), "[" + r.getDevice().getAddress() + "]"); m.disassociate(r.getDevice().getAddress()); eq(m.getAssociations().size(), 0);
        });
    }
}
