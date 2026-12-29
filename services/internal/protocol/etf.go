// Package protocol contains wire codecs for the 2017 Discord gateway.
//
// ETF (Erlang External Term Format) subset compatible with Discord's
// discord_erlpack (v6 gateway, encoding=etf): version byte 131, maps for
// objects (atom keys), binaries for strings, atoms for true/false/nil.
package protocol

import (
	"bytes"
	"encoding/binary"
	"encoding/json"
	"errors"
	"fmt"
	"math"
	"math/big"
	"sort"
	"strconv"
	"strings"
)

const ETFVersion = 131

// Atom is an Erlang atom (used for e.g. "online", "true").
type Atom string

// ETF numeric tags.
const (
	tagNewFloat     = 70
	tagBitBinary    = 77
	tagSmallInt     = 97
	tagInt          = 98
	tagOldFloat     = 99
	tagAtom         = 100
	tagSmallTuple   = 104
	tagLargeTuple   = 105
	tagNil          = 106
	tagString       = 107
	tagList         = 108
	tagBinary       = 109
	tagSmallBig     = 110
	tagSmallAtom    = 115
	tagMap          = 116
	tagAtomUTF8     = 118
	tagSmallAtomUTF = 119
)

// EncodeETF encodes v (Erlang external term format, with 131 version byte).
func EncodeETF(v any) ([]byte, error) {
	var buf bytes.Buffer
	buf.WriteByte(ETFVersion)
	if err := encodeTerm(&buf, v); err != nil {
		return nil, err
	}
	return buf.Bytes(), nil
}

func encodeTerm(buf *bytes.Buffer, v any) error {
	switch x := v.(type) {
	case nil:
		buf.WriteByte(tagNil)
	case bool:
		if x {
			writeAtom(buf, "true")
		} else {
			writeAtom(buf, "false")
		}
	case Atom:
		writeAtom(buf, string(x))
	case string:
		writeBinary(buf, []byte(x))
	case []byte:
		writeBinary(buf, x)
	case int:
		return encodeInt(buf, int64(x))
	case int32:
		return encodeInt(buf, int64(x))
	case int64:
		return encodeInt(buf, x)
	case uint64:
		if x <= math.MaxInt64 {
			return encodeInt(buf, int64(x))
		}
		return encodeBig(buf, new(big.Int).SetUint64(x))
	case float64:
		buf.WriteByte(tagNewFloat)
		var b [8]byte
		binary.BigEndian.PutUint64(b[:], math.Float64bits(x))
		buf.Write(b[:])
	case float32:
		return encodeTerm(buf, float64(x))
	case []any:
		if len(x) > math.MaxUint32 {
			return errors.New("etf: list too long")
		}
		buf.WriteByte(tagList)
		var b [4]byte
		binary.BigEndian.PutUint32(b[:], uint32(len(x)))
		buf.Write(b[:])
		for _, e := range x {
			if err := encodeTerm(buf, e); err != nil {
				return err
			}
		}
		buf.WriteByte(tagNil)
	case []string:
		list := make([]any, len(x))
		for i, s := range x {
			list[i] = s
		}
		return encodeTerm(buf, list)
	case map[string]any:
		keys := make([]string, 0, len(x))
		for k := range x {
			keys = append(keys, k)
		}
		sort.Strings(keys)
		buf.WriteByte(tagMap)
		var b [4]byte
		binary.BigEndian.PutUint32(b[:], uint32(len(keys)))
		buf.Write(b[:])
		for _, k := range keys {
			writeAtom(buf, k)
			if err := encodeTerm(buf, x[k]); err != nil {
				return err
			}
		}
	default:
		// Fall back to JSON representation (covers structs and typed slices).
		norm, err := ToJSONValue(x)
		if err != nil {
			return fmt.Errorf("etf: unsupported type %T: %w", v, err)
		}
		return encodeTerm(buf, norm)
	}
	return nil
}

func writeAtom(buf *bytes.Buffer, s string) {
	if len(s) <= 255 {
		buf.WriteByte(tagSmallAtomUTF)
		buf.WriteByte(byte(len(s)))
	} else {
		buf.WriteByte(tagAtomUTF8)
		var b [2]byte
		binary.BigEndian.PutUint16(b[:], uint16(len(s)))
		buf.Write(b[:])
	}
	buf.WriteString(s)
}

func writeBinary(buf *bytes.Buffer, b []byte) {
	if len(b) > math.MaxUint32 {
		b = b[:math.MaxUint32]
	}
	buf.WriteByte(tagBinary)
	var h [4]byte
	binary.BigEndian.PutUint32(h[:], uint32(len(b)))
	buf.Write(h[:])
	buf.Write(b)
}

func encodeInt(buf *bytes.Buffer, n int64) error {
	switch {
	case n >= 0 && n <= 255:
		buf.WriteByte(tagSmallInt)
		buf.WriteByte(byte(n))
	case n >= math.MinInt32 && n <= math.MaxInt32:
		buf.WriteByte(tagInt)
		var b [4]byte
		binary.BigEndian.PutUint32(b[:], uint32(int32(n)))
		buf.Write(b[:])
	default:
		return encodeBig(buf, big.NewInt(n))
	}
	return nil
}

func encodeBig(buf *bytes.Buffer, n *big.Int) error {
	sign := byte(0)
	abs := new(big.Int).Abs(n)
	if n.Sign() < 0 {
		sign = 1
	}
	be := abs.Bytes() // big-endian
	if len(be) > 255 {
		return errors.New("etf: integer too large")
	}
	buf.WriteByte(tagSmallBig)
	buf.WriteByte(byte(len(be)))
	buf.WriteByte(sign)
	for i := len(be) - 1; i >= 0; i-- { // little-endian digits
		buf.WriteByte(be[i])
	}
	return nil
}

// DecodeETF decodes an ETF term (expects the 131 version byte).
// Maps become map[string]any, atoms become Atom (true/false/nil folded to
// bool/nil), binaries become string, lists/tuples become []any, integers int64.
func DecodeETF(data []byte) (any, error) {
	if len(data) == 0 {
		return nil, errors.New("etf: empty payload")
	}
	r := bytes.NewReader(data)
	ver, err := r.ReadByte()
	if err != nil {
		return nil, err
	}
	if ver != ETFVersion {
		return nil, fmt.Errorf("etf: bad version %d", ver)
	}
	v, err := decodeTerm(r)
	if err != nil {
		return nil, err
	}
	return v, nil
}

func atomValue(s string) any {
	switch s {
	case "true":
		return true
	case "false":
		return false
	case "nil", "undefined", "null":
		return nil
	}
	return Atom(s)
}

func decodeTerm(r *bytes.Reader) (any, error) {
	tag, err := r.ReadByte()
	if err != nil {
		return nil, err
	}
	switch tag {
	case tagNil:
		return nil, nil
	case tagSmallInt:
		b, err := r.ReadByte()
		return int64(b), err
	case tagInt:
		var b [4]byte
		if _, err := readFull(r, b[:]); err != nil {
			return nil, err
		}
		return int64(int32(binary.BigEndian.Uint32(b[:]))), nil
	case tagNewFloat:
		var b [8]byte
		if _, err := readFull(r, b[:]); err != nil {
			return nil, err
		}
		return math.Float64frombits(binary.BigEndian.Uint64(b[:])), nil
	case tagOldFloat:
		var b [31]byte
		if _, err := readFull(r, b[:]); err != nil {
			return nil, err
		}
		f, err := strconv.ParseFloat(strings.TrimRight(string(b[:]), "\x00"), 64)
		return f, err
	case tagAtom, tagAtomUTF8, tagSmallAtom, tagSmallAtomUTF:
		s, err := decodeAtomText(r, tag)
		if err != nil {
			return nil, err
		}
		return atomValue(s), nil
	case tagString:
		n, err := readU16(r)
		if err != nil {
			return nil, err
		}
		b := make([]byte, n)
		if _, err := readFull(r, b); err != nil {
			return nil, err
		}
		return string(b), nil
	case tagBinary:
		n, err := readU32(r)
		if err != nil {
			return nil, err
		}
		b := make([]byte, n)
		if _, err := readFull(r, b); err != nil {
			return nil, err
		}
		return string(b), nil
	case tagBitBinary:
		n, err := readU32(r)
		if err != nil {
			return nil, err
		}
		if _, err := r.ReadByte(); err != nil { // trailing bits count
			return nil, err
		}
		b := make([]byte, n)
		if _, err := readFull(r, b); err != nil {
			return nil, err
		}
		return string(b), nil
	case tagList:
		n, err := readU32(r)
		if err != nil {
			return nil, err
		}
		if n > 1<<20 {
			return nil, errors.New("etf: list too long")
		}
		out := make([]any, 0, n)
		for i := uint32(0); i < n; i++ {
			v, err := decodeTerm(r)
			if err != nil {
				return nil, err
			}
			out = append(out, v)
		}
		// tail must be nil for proper lists
		tail, err := decodeTerm(r)
		if err != nil {
			return nil, err
		}
		if tail != nil {
			out = append(out, tail)
		}
		return out, nil
	case tagSmallTuple:
		n, err := r.ReadByte()
		if err != nil {
			return nil, err
		}
		return decodeTuple(r, int(n))
	case tagLargeTuple:
		n, err := readU32(r)
		if err != nil {
			return nil, err
		}
		return decodeTuple(r, int(n))
	case tagMap:
		n, err := readU32(r)
		if err != nil {
			return nil, err
		}
		if n > 1<<20 {
			return nil, errors.New("etf: map too large")
		}
		m := make(map[string]any, n)
		for i := uint32(0); i < n; i++ {
			k, err := decodeTerm(r)
			if err != nil {
				return nil, err
			}
			v, err := decodeTerm(r)
			if err != nil {
				return nil, err
			}
			m[KeyString(k)] = v
		}
		return m, nil
	case tagSmallBig:
		n, err := r.ReadByte()
		if err != nil {
			return nil, err
		}
		sign, err := r.ReadByte()
		if err != nil {
			return nil, err
		}
		be := make([]byte, int(n))
		for i := int(n) - 1; i >= 0; i-- {
			b, err := r.ReadByte()
			if err != nil {
				return nil, err
			}
			be[i] = b
		}
		z := new(big.Int).SetBytes(be)
		if sign != 0 {
			z.Neg(z)
		}
		if z.IsInt64() {
			return z.Int64(), nil
		}
		f, _ := new(big.Float).SetInt(z).Float64()
		return f, nil
	default:
		return nil, fmt.Errorf("etf: unsupported tag %d", tag)
	}
}

func decodeAtomText(r *bytes.Reader, tag byte) (string, error) {
	var n int
	switch tag {
	case tagAtom, tagAtomUTF8:
		u, err := readU16(r)
		if err != nil {
			return "", err
		}
		n = int(u)
	case tagSmallAtom, tagSmallAtomUTF:
		b, err := r.ReadByte()
		if err != nil {
			return "", err
		}
		n = int(b)
	}
	b := make([]byte, n)
	if _, err := readFull(r, b); err != nil {
		return "", err
	}
	return string(b), nil
}

func decodeTuple(r *bytes.Reader, n int) ([]any, error) {
	if n > 1<<20 {
		return nil, errors.New("etf: tuple too large")
	}
	out := make([]any, 0, n)
	for i := 0; i < n; i++ {
		v, err := decodeTerm(r)
		if err != nil {
			return nil, err
		}
		out = append(out, v)
	}
	return out, nil
}

func readFull(r *bytes.Reader, b []byte) (int, error) {
	n, err := r.Read(b)
	if err != nil {
		return n, err
	}
	if n != len(b) {
		return n, errors.New("etf: unexpected end of buffer")
	}
	return n, nil
}

func readU16(r *bytes.Reader) (uint16, error) {
	var b [2]byte
	_, err := readFull(r, b[:])
	return binary.BigEndian.Uint16(b[:]), err
}

func readU32(r *bytes.Reader) (uint32, error) {
	var b [4]byte
	_, err := readFull(r, b[:])
	return binary.BigEndian.Uint32(b[:]), err
}

// KeyString converts an ETF-decoded map key/value into a plain Go string.
func KeyString(v any) string {
	switch x := v.(type) {
	case string:
		return x
	case Atom:
		return string(x)
	case []byte:
		return string(x)
	default:
		return fmt.Sprint(v)
	}
}

// ToJSONValue normalises arbitrary Go values into JSON-generic values
// (map[string]any, []any, string, bool, nil, int64, float64) suitable for ETF.
func ToJSONValue(v any) (any, error) {
	b, err := json.Marshal(v)
	if err != nil {
		return nil, err
	}
	dec := json.NewDecoder(bytes.NewReader(b))
	dec.UseNumber()
	var out any
	if err := dec.Decode(&out); err != nil {
		return nil, err
	}
	return normalizeNumbers(out), nil
}

func normalizeNumbers(v any) any {
	switch x := v.(type) {
	case json.Number:
		if i, err := x.Int64(); err == nil {
			return i
		}
		if f, err := x.Float64(); err == nil {
			return f
		}
		return x.String()
	case map[string]any:
		for k, e := range x {
			x[k] = normalizeNumbers(e)
		}
		return x
	case []any:
		for i, e := range x {
			x[i] = normalizeNumbers(e)
		}
		return x
	default:
		return v
	}
}

// GetInt extracts an integer from an ETF-decoded value (int64/json.Number/float64).
func GetInt(v any) (int64, bool) {
	switch x := v.(type) {
	case int64:
		return x, true
	case int:
		return int64(x), true
	case float64:
		return int64(x), true
	case json.Number:
		i, err := x.Int64()
		return i, err == nil
	case uint64:
		if x <= math.MaxInt64 {
			return int64(x), true
		}
	}
	return 0, false
}
