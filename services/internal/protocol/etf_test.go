package protocol

import (
	"bytes"
	"testing"
)

func TestETFRoundTrip(t *testing.T) {
	in := map[string]any{
		"op": int64(2),
		"d": map[string]any{
			"token": "abc.def",
			"properties": map[string]any{
				"$os":      "Windows",
				"$browser": "Discord Client",
				"$device":  "",
			},
			"compress":        true,
			"large_threshold": int64(250),
			"nil_field":       nil,
			"list":            []any{"a", int64(2), 3.5, false},
			"big":             int64(1) << 40,
			"neg":             int64(-1234567),
		},
	}
	enc, err := EncodeETF(in)
	if err != nil {
		t.Fatalf("encode: %v", err)
	}
	if enc[0] != ETFVersion {
		t.Fatalf("missing version byte, got %d", enc[0])
	}
	dec, err := DecodeETF(enc)
	if err != nil {
		t.Fatalf("decode: %v", err)
	}
	root, ok := dec.(map[string]any)
	if !ok {
		t.Fatalf("root is %T", dec)
	}
	if op, _ := GetInt(root["op"]); op != 2 {
		t.Fatalf("op=%v", root["op"])
	}
	d := root["d"].(map[string]any)
	if d["token"] != "abc.def" {
		t.Fatalf("token=%v (%T)", d["token"], d["token"])
	}
	props := d["properties"].(map[string]any)
	if KeyString(props["$browser"]) != "Discord Client" {
		t.Fatalf("props=%v", props)
	}
	if d["compress"] != true {
		t.Fatalf("compress=%v", d["compress"])
	}
	if d["nil_field"] != nil {
		t.Fatalf("nil_field=%v", d["nil_field"])
	}
	list := d["list"].([]any)
	if len(list) != 4 || list[0] != "a" || list[3] != false {
		t.Fatalf("list=%v", list)
	}
	if n, _ := GetInt(d["big"]); n != 1<<40 {
		t.Fatalf("big=%v", d["big"])
	}
	if n, _ := GetInt(d["neg"]); n != -1234567 {
		t.Fatalf("neg=%v", d["neg"])
	}
}

func TestETFKnownBytes(t *testing.T) {
	// Simple sanity: SMALL_INTEGER 42 => 0x83 0x61 0x2a
	b, err := EncodeETF(int64(42))
	if err != nil {
		t.Fatal(err)
	}
	if !bytes.Equal(b, []byte{131, 97, 42}) {
		t.Fatalf("got % x", b)
	}
	// "ok" atom small utf8: 83 77 2 'o' 'k'
	b, err = EncodeETF(Atom("ok"))
	if err != nil {
		t.Fatal(err)
	}
	if !bytes.Equal(b, []byte{131, 119, 2, 'o', 'k'}) {
		t.Fatalf("got % x", b)
	}
	// map with one key "a" -> 1 (keys sorted): MAP_EXT(116) u32(1) atom"a" smallint 1
	b, err = EncodeETF(map[string]any{"a": 1})
	if err != nil {
		t.Fatal(err)
	}
	want := []byte{131, 116, 0, 0, 0, 1, 119, 1, 'a', 97, 1}
	if !bytes.Equal(b, want) {
		t.Fatalf("got % x want % x", b, want)
	}
}

func TestETFBigNumber(t *testing.T) {
	// negative large number uses SMALL_BIG_EXT
	in := int64(-(1 << 40))
	b, err := EncodeETF(in)
	if err != nil {
		t.Fatal(err)
	}
	v, err := DecodeETF(b)
	if err != nil {
		t.Fatal(err)
	}
	n, _ := GetInt(v)
	if n != in {
		t.Fatalf("got %v want %v", n, in)
	}
}

func TestETFJSONValue(t *testing.T) {
	type msg struct {
		ID   string `json:"id"`
		Type int    `json:"type"`
	}
	v, err := ToJSONValue(msg{ID: "1", Type: 0})
	if err != nil {
		t.Fatal(err)
	}
	m := v.(map[string]any)
	if m["id"] != "1" || m["type"] != int64(0) {
		t.Fatalf("unexpected %#v", m)
	}
	if _, err := EncodeETF(msg{ID: "1", Type: 0}); err != nil {
		t.Fatalf("encode struct via fallback: %v", err)
	}
}
