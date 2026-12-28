package id.tinydroid.umum;

import android.os.*;

/** Of the same name in both apps, and with something else in it */
public class Barang implements Parcelable {
    public final String s;
    public Barang(String s) { this.s = s; }
    public int describeContents() { return 0; }
    public void writeToParcel(Parcel p, int f) { p.writeString("tuan:" + s); }
    public static final Creator<Barang> CREATOR = new Creator<Barang>() { public Barang createFromParcel(Parcel p) { return new Barang(p.readString()); } public Barang[] newArray(int n) { return new Barang[n]; } };
}
