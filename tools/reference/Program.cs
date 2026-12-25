using System.Globalization; using System.Numerics; using System.Text;
using ForzaTechStudio.Services; using ForzaTools.Bundles; using ForzaTools.Bundles.Blobs; using ForzaTools.CarScene;
CultureInfo.DefaultThreadCurrentCulture = CultureInfo.CurrentCulture = CultureInfo.InvariantCulture;
string o = args[0]; Directory.CreateDirectory(o);
GeometryInput Shape(string name, Vector3 c, Vector3 r, int seg, float uvScale) {
  var p=new List<Vector3>(); var n=new List<Vector3>(); var u0=new List<Vector2>(); var u1=new List<Vector2>(); var t=new List<Vector4>(); var col=new List<Vector4>(); var ix=new List<int>();
  for(int y=0;y<=seg;y++) for(int x=0;x<=seg*2;x++){ float a=x*MathF.PI/seg,b=y*MathF.PI/seg; var d=new Vector3(MathF.Sin(b)*MathF.Cos(a),MathF.Cos(b),MathF.Sin(b)*MathF.Sin(a));
    p.Add(c+d*r); n.Add(Vector3.Normalize(d/r)); u0.Add(new((float)x/(seg*2),(float)y/seg)); u1.Add(new((float)x/(seg*2)*uvScale-0.5f,(float)y/seg*uvScale)); t.Add(new(-MathF.Sin(a),0,MathF.Cos(a),1)); col.Add(new((float)x/(seg*2),(float)y/seg,0.5f,1)); }
  for(int y=0;y<seg;y++) for(int x=0;x<seg*2;x++){ int i=y*(seg*2+1)+x,j=i+seg*2+1; ix.AddRange(new[]{i,i+1,j,i+1,j+1,j}); }
  return new GeometryInput{Name=name,Positions=p.ToArray(),Normals=n.ToArray(),UVChannels=new[]{u0.ToArray(),u1.ToArray()},Tangents=t.ToArray(),Colors=col.ToArray(),Indices=ix.ToArray()};
}
string V(params float[] f)=>string.Join(" ",f.Select(x=>x.ToString("R")));
void Dump(string file, Bundle b) {
  var sb=new StringBuilder(); var res=new ModelImporter().ExtractModels(b);
  foreach(var m in res.Meshes){ var s=m.SourceMesh!; sb.AppendLine($"mesh|{m.Name}|{m.MaterialName}|{s.LODFlags}|{m.BoneName}|{m.RawPositions!.Length}|{m.Indices!.Length}|{m.UvChannels!.Count}");
    sb.AppendLine("i "+string.Join(" ",m.Indices));
    for(int i=0;i<m.RawPositions.Length;i++){ var r=m.RawPositions[i]; var w=Vector3.Transform(new Vector3(r.X*s.PositionScale.X+s.PositionTranslate.X,r.Y*s.PositionScale.Y+s.PositionTranslate.Y,r.Z*s.PositionScale.Z+s.PositionTranslate.Z),m.BoneTransform);
      var nn=Vector3.Normalize(Vector3.TransformNormal(m.Normals![i],m.BoneTransform)); var l=V(w.X,w.Y,w.Z,nn.X,nn.Y,nn.Z);
      for(int k=0;k<2&&k<m.UvChannels.Count;k++){ var uv=TexCoordTransformService.ToExportSpace(m,k,new[]{m.UvChannels[k][i]})[0]; l+=" "+V(uv.X,uv.Y);} sb.AppendLine("v "+l);} }
  File.WriteAllText(file,sb.ToString());
}
void Save(string name, Bundle b, bool dump){ var ms=new MemoryStream(); b.Serialize(ms); File.WriteAllBytes($"{o}/{name}.modelbin",ms.ToArray()); if(dump){ ms.Position=0; var again=new Bundle(); again.Load(ms); Dump($"{o}/{name}.txt",again);} }
var svc=new ModelBuilderService();
foreach (var tgt in new[]{ForzaGameTarget.FM5,ForzaGameTarget.FH2,ForzaGameTarget.FM6,ForzaGameTarget.FH3,ForzaGameTarget.FM7,ForzaGameTarget.FH4,ForzaGameTarget.FH5,ForzaGameTarget.FM2023,ForzaGameTarget.FH6}) {
  var skel=new SkeletonBlob{Tag=Bundle.TAG_BLOB_Skeleton,VersionMajor=1,VersionMinor=0}; skel.Bones.Clear();
  skel.Bones.Add(new Bone{Name="root",Matrix=Matrix4x4.CreateRotationY(0.4f)*Matrix4x4.CreateTranslation(0.1f,0.2f,0.3f)});
  skel.Bones.Add(new Bone{Name="boneDoorLF",ParentId=0,Matrix=Matrix4x4.CreateRotationZ(0.3f)*Matrix4x4.CreateTranslation(-1,0.5f,0.25f)});
  var objs=new List<ObjectBuildData>{
    new(){Geometry=svc.ProcessGeometry(Shape("body",new(0,0.5f,0),new(0.9f,0.5f,2f),6,3f),tgt),MaterialName="carpaint",ObjectName="body"},
    new(){Geometry=svc.ProcessGeometry(Shape("glass",new(0,1.1f,-0.1f),new(0.7f,0.3f,0.9f),5,1f),tgt),MaterialName="glass_window",ObjectName="glass",IsTransparent=true,IsOpaque=false}};
  var b=svc.CreateBundleFromObjects(objs,tgt,new[]{0,1},false,true,skel);
  var ms=b.Blobs.OfType<MeshBlob>().ToList(); for(int i=0;i<ms.Count;i++) ms[i].RigidBoneIndex=(short)(i%2);
  Save("ref_"+tgt.ToString().ToLowerInvariant(),b,true);
}
// Textured model with every parameter type
foreach (var (nm,maj,min,bmin) in new[]{("textured_v1",(byte)1,(byte)1,(byte)0),("textured_v3",(byte)3,(byte)1,(byte)1)}) {
  var g=svc.ProcessGeometry(Shape("panel",new(0,0,0),new(1,1,1),12,1f),ForzaGameTarget.FH6);
  var b=svc.CreateBundleFromObjects(new List<ObjectBuildData>{new(){Geometry=g,MaterialName="panel",ObjectName="panel"}},ForzaGameTarget.FH6,new[]{0},false,false,null);
  var mp=b.Blobs.OfType<MaterialBlob>().First().Bundle.Blobs.OfType<MaterialShaderParameterBlob>().First(); mp.VersionMajor=2; mp.VersionMinor=bmin;
  void P(uint h,ShaderParameterType t,object v)=>mp.Parameters.Add(new ShaderParameter{VersionMajor=maj,VersionMinor=min,NameHash=h,Type=t,Value=v,UnkV3_1=h%2});
  P(1,ShaderParameterType.Float,0.5f); P(2,ShaderParameterType.Bool,true); P(3,ShaderParameterType.Int,7); P(4,ShaderParameterType.Vector2,new Vector2(3,4));
  P(5,ShaderParameterType.Sampler,new SamplerParameter{AddressU=1,AddressV=1,UnkType=1}); P(6,ShaderParameterType.ColorGradient,new ColorGradientParameter{Values=new List<Vector4>{Vector4.One,Vector4.Zero}});
  P(7,ShaderParameterType.Texture2D,new TextureParameter{Path=@"Game:\Media\cars\TEST\textures\tex_nrml.swatchbin"}); P(0xEA718FBE,ShaderParameterType.Color,new Vector4(0.25f,0.5f,0.75f,1));
  P(8,ShaderParameterType.Texture2D,new TextureParameter{Path=@"Game:\Media\cars\TEST\textures\tex_diff.swatchbin"});
  Save(nm,b,false);
}
// BXML and string tables
{
  var root=new FileFormats.BXMLNode{Name="CarScene",Flags=(FileFormats.BXMLNodeFlags)7}; root.Attributes.Add(new("Version","103")); root.Attributes.Add(new("Name","Größe <root> & \"x\""));
  for(int i=0;i<300;i++){ var c=new FileFormats.BXMLNode{Name=i%3==0?"property":"Item",Flags=(FileFormats.BXMLNodeFlags)3}; c.Attributes.Add(new("id","id"+i)); c.Attributes.Add(new("value",(i*0.5f).ToString())); root.Children.Add(c); }
  FileFormats.BXMLWriter.ToFile(new FileFormats.BXMLFile{Root=root},$"{o}/scene.bxml");
  var small=new FileFormats.BXMLNode{Name="a",Flags=(FileFormats.BXMLNodeFlags)5}; small.Children.Add(new FileFormats.BXMLNode{Name="B",Flags=(FileFormats.BXMLNodeFlags)1}); FileFormats.BXMLWriter.ToFile(new FileFormats.BXMLFile{Root=small},$"{o}/small.bxml");
  var rows=new List<(uint HashId,string KeyName,string Content)>{(1,"CAR_A","Bärenstark"),(0xFFFFFFFF,"","ohne Schlüssel"),(77,"KEY_77","日本語 \"quote\"")};
  ForzaTechStudio.ViewModels.StrFileWriter.Write($"{o}/table_utf16.str","CarNames",0x0400,rows);
  ForzaTechStudio.ViewModels.StrFileWriter.Write($"{o}/table_utf8.str","CarNames",0x0800,rows);
}
// Car scenes
CarRenderModel M(ushort v,string path,Matrix4x4 m,string bone,short id,int groups){ var r=new CarRenderModel{Version=v,Path=path,Transform=m,BoneName=bone,BoneId=id,LODDetails=new LODFlags(0x7E),AssemblyName="asm",DrawGroups=new DrawGroups(groups),RawDrawGroupsValue=groups,IsDroppable=true,DropValue=1,DropPartId=2,MotorsportUnkV18="a",MotorsportUnkV19="b",HorizonUnkV21Path="c",AOSwatchPath="ao"};
  r.MaterialOverrides["paint"]=new byte[]{1,2,3,4,5}; r.MaterialIndexes.Add(new MaterialIndexEntry{Key="grp",Value=7}); r.DamageGuids.Add(Guid.NewGuid()); r.AOMapInfos.Add(new AOMapInfo{Version=3,Path="x.swatchbin"}); r.AOMapInfos.Add(new AOMapInfo{Version=1,Path="y"}); return r; }
foreach (var (nm,sv,ser,mv,upv) in new[]{("fh3",(ushort)4,GameSeries.Horizon,(ushort)15,(ushort)2),("fh5",(ushort)6,GameSeries.Horizon,(ushort)18,(ushort)3),("fh6",(ushort)7,GameSeries.Horizon,(ushort)21,(ushort)3),("fm7",(ushort)5,GameSeries.Motorsport,(ushort)14,(ushort)2),("fm2023",(ushort)10,GameSeries.Motorsport,(ushort)20,(ushort)4)}) {
  var sc=new Scene{Version=sv,Series=ser,Ordinal=1234,MediaName="TEST_Car_24",SkeletonPath="scene/skeleton.modelbin",LODDetails=new LODFlags(0x7E),BuildGuid=Guid.NewGuid()};
  var body=new Part{Version=(ushort)(ser==GameSeries.Motorsport&&sv>=10?3:2),Type=CCarParts.CarBody}; body.Models.Add(M(mv,@"Game:\Media\cars\TEST\scene\exterior\body.modelbin",Matrix4x4.Identity,"<root>",0,1)); body.Models.Add(M(mv,@"Game:\Media\cars\TEST\scene\door.modelbin",Matrix4x4.Identity,"boneDoorLF",1,1));
  sc.NonUpgradableParts.Add(new PartEntry{Type=CCarParts.CarBody,Part=body});
  var up=new UpgradablePart{Version=upv,Type=CCarParts.WheelStyle}; bool shared=upv>=3;
  var u0=new Upgrade{Version=(ushort)(shared?3:2),IsStock=true,Id=100}; var u1=new Upgrade{Version=(ushort)(shared?3:2),IsStock=false,Id=101}; up.Upgrades.Add(u0); up.Upgrades.Add(u1);
  var w0=M(mv,@"Game:\Media\cars\TEST\scene\wheel_L.modelbin",Matrix4x4.CreateRotationY(0.5f)*Matrix4x4.CreateTranslation(-0.8f,0.3f,1.3f),"spindleLF",3,1); var w1=M(mv,@"Game:\Media\cars\TEST\scene\wheel_upgrade.modelbin",Matrix4x4.CreateTranslation(-0.8f,0.3f,1.3f),"spindleLF",3,1);
  if(shared){ up.SharedModels.Add(new SharedCarModel{UpgradeIds={100,102},Model=w0}); up.SharedModels.Add(new SharedCarModel{UpgradeIds={101},Model=w1}); } else { u0.Models.Add(w0); u1.Models.Add(w1); }
  sc.UpgradableParts.Add(up); using var fs=File.Create($"{o}/scene_{nm}.carbin"); new CarbinFile{Scene=sc}.Save(fs);
}
// Lights, light presets, physics, manufacturer colors
{
  Vector4 R(float a)=>new(a,a+0.25f,-a,1); void F(string n,Action<Stream> w){ using var f=File.Create($"{o}/{n}"); w(f); }
  foreach(uint v in new uint[]{0,1,2,3}){ var d=new LightsBinParser.LightsBinData{Version=v}; d.Models.Add(new(){FullPath="/cars/test/headlightl_a.modelbin",BoneIndex=4}); d.Models.Add(new(){FullPath="",BoneIndex=0});
    for(int i=0;i<2;i++) d.Groups.Add(new(){Id=0x02D72514u+(uint)i,Flags=5,AttachmentIndex=(uint)i,Pos=R(i),Rot=R(2),DamagePos=R(3),DamageRot=R(4),PresetName="Preset",V3Guid=new Guid("00112233-4455-6677-8899-aabbccddeeff")});
    d.LODOverrides.Add(new(){LodIndex=2,ArrayId=1,Pos=R(5),Rot=R(6),DamagePos=R(7),DamageRot=R(8)}); F($"lights_v{v}.bin",f=>new LightsBinParser().Serialize(f,d)); }
  foreach(uint v in new uint[]{1,2}){ var d=new LightPresetsBinParser.LightPresetsData{Version=v}; for(uint i=0;i<2;i++){ var p=new LightPresetsBinParser.LightPreset{Id=77+i};
      void A(byte id,Action<LightPresetsBinParser.LightParameter> set){ var x=new LightPresetsBinParser.LightParameter{Id=id}; set(x); p.Parameters.Add(x);} A(0,x=>x.SetBool(true)); A(1,x=>x.SetUInt32(1)); A(2,x=>x.SetVec3(new(1,0.5f,0.25f))); A(3,x=>x.SetFloat(12.5f)); A(0x0B,x=>x.SetString("game:\\media\\beam.swatchbin")); A(0x0C,x=>{}); d.PresetIds.Add(77+i); d.Presets.Add(p); }
    F($"lightpresets_v{v}.bin",f=>new LightPresetsBinParser().Serialize(f,d)); }
  PhysicsDefinitionParser.PhysicsDefinition D(uint v){ var t=new PhysicsDefinitionParser.AABB{Min=R(1),Max=R(2),Radius=3}; var d=new PhysicsDefinitionParser.PhysicsDefinition{Version=v,InertiaTensor=t,InverseInertiaTensor=t,HalfExtents=new(1,2,3),BoundingRadius=4,AabbCentreOffset=new(5,6,7)};
    d.Shapes.Add(new(){Type=PhysicsDefinitionParser.ECollisionShapeType.Sphere,Sphere=new(){Radius=2}}); d.Shapes.Add(new(){Type=PhysicsDefinitionParser.ECollisionShapeType.Box,Box=new(){HalfExtents=new(1,2,3)}});
    d.Shapes.Add(new(){Type=PhysicsDefinitionParser.ECollisionShapeType.ConvexHull,ConvexHull=new(){Vertices={new(1,2,3),new(4,5,6)}}}); d.Shapes.Add(new(){Type=PhysicsDefinitionParser.ECollisionShapeType.PointCloud,PointCloud=new(){Points={new(1,2,3),new(4,5,6),new(7,8,9)}}}); return d; }
  foreach(uint v in new uint[]{7,30}){ var d=D(v); d.Children.Add(D(v)); d.UnkBlocks.Add(new(){Unk1=9,Unk2=new byte[]{1,2,3}}); F($"physics_v{v}.bin",f=>new PhysicsDefinitionParser().Serialize(f,new(){Definitions={d,D(v)},MaxGlobalIndex=11})); }
  foreach(var (n,maj,min,sec) in new[]{("v1",1,0,false),("v1_1",1,1,false),("v2",2,0,false),("v2_secondary",2,0,true)}){ var cb=new ManufacturerColorsBlob{Tag=0x4D4E434C,VersionMajor=(byte)maj,VersionMinor=(byte)min,Fh6UsesSecondaryEntries=sec};
    for(int g=0;g<2;g++){ var gr=new ManufacturerColorGroup{PrimaryGroupPreviewColor=new(1,0,0),SecondaryGroupPreviewColor=new(0,1,0)}; var l=new List<ManufacturerColorEntry>(); for(int i=0;i<2;i++) l.Add(new(){MaterialIndexMask=(uint)(i+3),PreviewColor=new(0.1f,0.2f,0.3f*i),MaterialNames={"Body","p_WingEndPlates"},Path="game:\\media\\paint"+i+".materialbin"}); if(sec) l.Add(new(){IsFh6Secondary=true,PreviewColor=new(1,1,1),Path="second"}); gr.Entries=l; cb.Groups.Add(gr); }
    var b=new Bundle{VersionMajor=1,VersionMinor=1}; b.Blobs.Add(cb); F($"colors_{n}.bin",f=>b.Serialize(f)); }
}
// Texture: 8x8 BC1 with two mips
var dds=new MemoryStream(); var bw=new BinaryWriter(dds); bw.Write(0x20534444); bw.Write(124); bw.Write(0xA1007); bw.Write(8); bw.Write(8); bw.Write(32); bw.Write(1); bw.Write(2); for(int i=0;i<11;i++) bw.Write(0); bw.Write(32); bw.Write(4); bw.Write(0x30315844); for(int i=0;i<5;i++) bw.Write(0); bw.Write(0x401008); for(int i=0;i<4;i++) bw.Write(0); bw.Write(72); bw.Write(3); bw.Write(0); bw.Write(1); bw.Write(0);
foreach (ushort c in new ushort[]{0xF800,0x07E0,0x001F,0xFFFF,0xF800}) { bw.Write(c); bw.Write((ushort)0); bw.Write(0); }
File.WriteAllBytes($"{o}/tex.dds",dds.ToArray()); new SwatchbinService().CreateSwatchbin($"{o}/tex.dds",$"{o}/tex.swatchbin");
Console.WriteLine("ok "+string.Join(" ",Directory.GetFiles(o).Select(f=>Path.GetFileName(f)+":"+new FileInfo(f).Length)));
