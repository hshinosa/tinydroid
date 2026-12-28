#!/usr/bin/env python3
"""tables.py <folder>: write core/src/av1/tables.rs and tables.bin from the text of the standard, a copy of https://github.com/AOMediaCodec/av1-spec.
What it prints is the type of every group of chances, in the order of tables.bin; core/src/av1/cdf.rs has them in the same order."""
import os, re, struct, sys
D = sys.argv[1]
src = '\n'.join(open(os.path.join(D, n)).read() for n in ['10.additional.tables.md', '08.decoding.process.md', '09.parsing.process.md', '06.bitstream.syntax.md'])
C={}
for l in open(os.path.join(D, '03.symbols.md')):
    m=re.match(r'\| `(\w+)`\s*\| *([^|]+?) *\|',l)
    if m:
        try: C[m[1]] = eval(m[2].replace('\\', ''), {'__builtins__': {}}, C)
        except Exception: pass # a note, not a number
def enum(names,start=0):
    for i,n in enumerate(names.split()): C[n]=start+i
enum('BLOCK_4X4 BLOCK_4X8 BLOCK_8X4 BLOCK_8X8 BLOCK_8X16 BLOCK_16X8 BLOCK_16X16 BLOCK_16X32 BLOCK_32X16 BLOCK_32X32 BLOCK_32X64 BLOCK_64X32 BLOCK_64X64 BLOCK_64X128 BLOCK_128X64 BLOCK_128X128 BLOCK_4X16 BLOCK_16X4 BLOCK_8X32 BLOCK_32X8 BLOCK_16X64 BLOCK_64X16')
enum('TX_4X4 TX_8X8 TX_16X16 TX_32X32 TX_64X64 TX_4X8 TX_8X4 TX_8X16 TX_16X8 TX_16X32 TX_32X16 TX_32X64 TX_64X32 TX_4X16 TX_16X4 TX_8X32 TX_32X8 TX_16X64 TX_64X16')
enum('DC_PRED V_PRED H_PRED D45_PRED D135_PRED D113_PRED D157_PRED D203_PRED D67_PRED SMOOTH_PRED SMOOTH_V_PRED SMOOTH_H_PRED PAETH_PRED UV_CFL_PRED')
enum('WEDGE_HORIZONTAL WEDGE_VERTICAL WEDGE_OBLIQUE27 WEDGE_OBLIQUE63 WEDGE_OBLIQUE117 WEDGE_OBLIQUE153')
C['RESTORE_SWITCHABLE']=3; C['MV_JOINTS']=4
def table(name):
    ms=[m for m in re.finditer(r'(?m)^ *'+name+r' *((?:\[[^=]*?\])+) *= *',src)]
    assert ms,name
    m=ms[0]; i=src.index('{',m.end()-1); d=0; j=i
    while True:
        if src[j]=='{': d+=1
        if src[j]=='}':
            d-=1
            if d==0: break
        j+=1
    s=src[i:j+1]; s=re.sub(r'/\*.*?\*/','',s,flags=re.S); s=re.sub(r'//.*','',s); s=re.sub(r'- +(\d)',r'-\1',s)
    s=s.replace('{','[').replace('}',']'); s=re.sub(r'(\d|\w)\s*\n\s*([-\w])',r'\1,\2',s)
    return eval(s, {'__builtins__': {}}, C)
def flat(t): return [x for e in t for x in flat(e)] if isinstance(t,list) else [t]
OUT = os.path.join(os.path.dirname(__file__), '../../core/src/av1/')
o=[]
def emit(name,ty,t,doc=None):
    def dims(t): return [len(t)]+dims(t[0]) if isinstance(t,list) else []
    d=dims(t); s=ty
    for n in reversed(d): s=f'[{s}; {n}]'
    def f(t): return '['+', '.join(f(x) for x in t)+']' if isinstance(t,list) else str(t)
    if doc: o.append('/// '+doc)
    body=f(t)
    # break long lines at commas
    line=f'pub const {name}: {s} = {body};' if len(body)<400 else f'pub static {name}: {s} = {body};'
    while len(line)>220:
        k=line.rfind(', ',0,220); 
        if k<0: break
        o.append(line[:k+1]); line='    '+line[k+2:]
    o.append(line)
T=table
o.append('''//! Constant tables, all of them from the "AV1 Bitstream & Decoding Process Specification" of the Alliance for Open Media, version 1.0.0 with errata 1. The larger ones are in tables.bin (tools/av1/tables.py puts
//! both together): the matrices for the quantizer, the noise that is laid over a picture and the chances of the symbols.

pub static DATA: &[u8] = include_bytes!("tables.bin");
''')
emit('W4','u8',T('Num_4x4_Blocks_Wide'),'Width and height of a block in samples of 4x4: 4x4, 4x8, 8x4, 8x8, 8x16 ... 128x128, 4x16, 16x4, 8x32, 32x8, 16x64, 64x16')
emit('H4','u8',T('Num_4x4_Blocks_High'))
emit('GROUP','u8',T('Size_Group'))
emit('MAX_TX','u8',T('Max_Tx_Size_Rect'),'The largest transform of a block, and how often it can be split')
emit('TX_DEPTH','u8',T('Max_Tx_Depth'))
emit('PARTS','u8',T('Partition_Subsize'),'What each way to cut a block makes of it. 22: that is not allowed')
emit('HALF','u8',[t[1][1] for t in T('Subsampled_Size')],'The block of the colours')
emit('TX_W','u8',T('Tx_Width_Log2'),'Transforms: 4x4 ... 64x64, 4x8, 8x4, 8x16, 16x8, 16x32, 32x16, 32x64, 64x32, 4x16, 16x4, 8x32, 32x8, 16x64, 64x16')
emit('TX_H','u8',T('Tx_Height_Log2'))
emit('TX_SPLIT','u8',T('Split_Tx_Size'))
emit('TX_SQR','u8',T('Tx_Size_Sqr'),'The largest square inside, and the smallest one around it')
emit('TX_UP','u8',T('Tx_Size_Sqr_Up'))
emit('MODE_TX','u8',T('Mode_To_Txfm'),'Which transform a way to guess the colours has')
emit('PAL_CTX','u8',[0 if x<0 else x for x in T('Palette_Color_Context')])
emit('ANGLE','u8',T('Mode_To_Angle'))
emit('SLOPE','u16',T('Dr_Intra_Derivative'))
for n in (4,8,16,32,64): emit(f'SM{n}','u8',T(f'Sm_Weights_Tx_{n}x{n}'))
emit('TAPS','i8',T('Intra_Filter_Taps'))
emit('KERNEL','u8',T('Intra_Edge_Kernel'))
emit('WEDGE_BITS','u8',T('Wedge_Bits'))
emit('DIV_MULT','u16',T('Div_Mult'))
emit('SUBPEL','i8',[[[x//2 for x in f] for f in k] for k in T('Subpel_Filters')],'The filters between the samples: plain, smooth, sharp, straight, and the first two for small blocks. All of them are even, these are their halves.')
emit('WARPED','i8',T('Warped_Filters'))
emit('DIV_LUT','u16',T('Div_Lut'))
emit('OBMC','u8',T('Obmc_Mask_2')+T('Obmc_Mask_4')+T('Obmc_Mask_8')+T('Obmc_Mask_16')+T('Obmc_Mask_32'),'How much of the block itself is left next to its neighbour: 2 samples, 4, 8, 16 and 32')
emit('WEDGE_ODD','u8',T('Wedge_Master_Oblique_Odd'))
emit('WEDGE_EVEN','u8',T('Wedge_Master_Oblique_Even'))
emit('WEDGE_UP','u8',T('Wedge_Master_Vertical'))
emit('WEDGES','u8',T('Wedge_Codebook'))
emit('II_WEIGHTS','u8',T('Ii_Weights_1d'))
emit('DIST','u8',T('Quant_Dist_Weight'))
emit('DIST_TO','u8',T('Quant_Dist_Lookup'))
emit('DC','u16',T('Dc_Qlookup')[:2],'8 and 10 bits')
emit('AC','u16',T('Ac_Qlookup')[:2])
emit('ROW_SHIFT','u8',T('Transform_Row_Shift'))
emit('SWEEP','i8',T('Cdef_Directions'))
emit('UPSCALE','i16',T('Upscale_Filter'))
emit('SGR','u8',T('Sgr_Params'))
co=T('Coeff_Base_Ctx_Offset'); 
assert all(a==0 or a==b for i,t in enumerate(co) for r,s in zip(t,co[2 if T('Tx_Width_Log2')[i]==T('Tx_Height_Log2')[i] else 7 if T('Tx_Width_Log2')[i]<T('Tx_Height_Log2')[i] else 8]) for a,b in zip(r,s))
emit('NEAR','u8',[co[2],co[7],co[8]],'The context of a coefficient by its line and column: of squares, of what is higher than wide, and the other way round')
open(OUT+'tables.rs','w').write('\n'.join(o)+'\n')
# tables.bin: numbers of 16 bits begin with the lower half; chances are what is missing to 32768, without the last one
b=bytearray()
q=T('Quantizer_Matrix');off=T('Qm_Offset')
for l in q:
    for m in l:
        a=m[336:]; b+=bytes(a[i*32+j] for i in range(32) for j in range(i+1)); b+=bytes(m[off[C['TX_32X16']]:][:512])
qn=len(b)
for x in T('Gaussian_Sequence'): b+=struct.pack('<h',x)
def cp(n): return lambda t: [t]*n
def cc(t): return [[t,t],[t,t]]
F=[('kf','Intra_Frame_Y_Mode'),('ymode','Y_Mode'),('uv','Uv_Mode_Cfl_Not_Allowed'),('uvcfl','Uv_Mode_Cfl_Allowed'),('angle','Angle_Delta'),('copy','Intrabc'),
('part8','Partition_W8'),('part16','Partition_W16'),('part32','Partition_W32'),('part64','Partition_W64'),('part128','Partition_W128'),('seg','Segment_Id'),('segpred','Segment_Id_Predicted'),
('tx8','Tx_8x8'),('tx16','Tx_16x16'),('tx32','Tx_32x32'),('tx64','Tx_64x64'),('txsplit','Txfm_Split'),('fimode','Filter_Intra_Mode'),('fi','Filter_Intra'),('filter','Interp_Filter'),
('motion','Motion_Mode'),('newmv','New_Mv'),('zeromv','Zero_Mv'),('refmv','Ref_Mv'),('cmode','Compound_Mode'),('drl','Drl_Mode'),('inter','Is_Inter'),('comp','Comp_Mode'),('skipmode','Skip_Mode'),('skip','Skip'),
('cref','Comp_Ref'),('cbwd','Comp_Bwd_Ref'),('sref','Single_Ref'),
('joint','Mv_Joint',cp(2)),('class','Mv_Class',cp(2)),('class0','Mv_Class0_Bit',cc),('fr','Mv_Fr',cp(2)),('fr0','Mv_Class0_Fr',cp(2)),('hp0','Mv_Class0_Hp',cc),('sign','Mv_Sign',cc),('bit','Mv_Bit',cc),('hp','Mv_Hp',cc),
('paly','Palette_Y_Mode'),('paluv','Palette_Uv_Mode'),('ysize','Palette_Y_Size'),('uvsize','Palette_Uv_Size')]
for n in range(2,9): F.append((f'col{n}',[f'Palette_Size_{n}_Y_Color',f'Palette_Size_{n}_Uv_Color']))
F+=[('dq','Delta_Q'),('dlf','Delta_Lf'),('dlfm','Delta_Lf',cp(4)),('itx1','Intra_Tx_Type_Set1'),('itx2','Intra_Tx_Type_Set2'),('etx1','Inter_Tx_Type_Set1'),('etx2','Inter_Tx_Type_Set2'),('etx3','Inter_Tx_Type_Set3'),
('obmc','Use_Obmc'),('ii','Inter_Intra'),('ctype','Comp_Ref_Type'),('cflsign','Cfl_Sign'),('uref','Uni_Comp_Ref'),('iiwedge','Wedge_Inter_Intra'),('group','Comp_Group_Idx'),('dist','Compound_Idx'),('mask','Compound_Type'),
('iimode','Inter_Intra_Mode'),('wedge','Wedge_Index'),('cfl','Cfl_Alpha'),('wiener','Use_Wiener'),('sgr','Use_Sgrproj'),('lr','Restoration_Type')]
K=[('zero','Txb_Skip'),('eob16','Eob_Pt_16'),('eob32','Eob_Pt_32'),('eob64','Eob_Pt_64'),('eob128','Eob_Pt_128'),('eob256','Eob_Pt_256'),('eob512','Eob_Pt_512'),('eob1024','Eob_Pt_1024'),('more','Eob_Extra'),('dcsign','Dc_Sign'),('last','Coeff_Base_Eob'),('base','Coeff_Base'),('br','Coeff_Br')]
def dims(t): return [len(t)]+dims(t[0]) if isinstance(t,list) else []
def leaves(t):
    if not isinstance(t[0],list): yield t
    else:
        for x in t: yield from leaves(x)
def ty(d):
    s=f'C<{d[-1]-1}>'
    for n in reversed(d[:-1]): s=f'[{s}; {n}]'
    return s
def put(t):
    for l in leaves(t):
        n=len(l)-1; assert l[-2]==32768 and l[-1]==0,l
        for x in l[:-2]: b.extend(struct.pack('<H',32768-x))
fields=[[],[]]
start=len(b)
def load(f):
    names=f[1]; t=[T(f'Default_{n}_Cdf') for n in names] if isinstance(names,list) else T(f'Default_{names}_Cdf')
    return f[2](t) if len(f)>2 else t
for f in F: t=load(f); fields[0].append((f[0],ty(dims(t)))); put(t)
mid=len(b)
for i in range(4):
    for f in K:
        t=load(f)[i]
        if i==0: fields[1].append((f[0],ty(dims(t))))
        put(t)
end=len(b)
print('matrices', qn, 'noise', start, 'chances', mid, 'of coefficients', end)
open(OUT+'tables.bin','wb').write(b)
for g in fields: print(', '.join(f'{a}: {t}' for a,t in g)); print()
