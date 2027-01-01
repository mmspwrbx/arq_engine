using System;
using System.IO;
using System.Linq;
using System.Text;
using System.Collections.Generic;
using System.Diagnostics;
using System.Threading.Tasks;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Input;
using System.Windows.Media;
using System.Windows.Threading;
using System.Text.RegularExpressions;
using System.Globalization;
using System.Runtime.InteropServices;
using Forms = System.Windows.Forms;
using Avalon = ICSharpCode.AvalonEdit;
using Dict = System.Collections.Generic.Dictionary<string, object>;

partial class Studio : Window {
 static Thickness Gap(double n){return new Thickness(n);}
 static TextBlock Text(string value,string color=ink,double size=14){
  return new TextBlock{Text=value,FontSize=size,Foreground=Color(color),VerticalAlignment=VerticalAlignment.Center,TextTrimming=TextTrimming.CharacterEllipsis};
 }
 static TextBox Box(string text){
  var box=new TextBox{Text=text,Padding=new Thickness(7,3,7,3),FontSize=14,Background=Color(well),Foreground=Color(ink),BorderBrush=Color(edge),CaretBrush=Color(gold),SelectionBrush=Color("#536887"),VerticalContentAlignment=VerticalAlignment.Center,Height=26};
  box.GotKeyboardFocus+=(s,e)=>box.SelectAll();return box;
 }
 static Button Btn(string name,Action action,bool accent=false){
  var b=new Button{Content=name,Height=27,FontSize=14,Foreground=Color(accent?gold:ink),Background=Color(accent?hot:panel),BorderThickness=Gap(0),Padding=new Thickness(10,2,10,2),Cursor=Cursors.Hand};
  b.Click+=(s,e)=>action();return b;
 }
 static StackPanel Row(params UIElement[] controls){var r=new StackPanel{Orientation=Orientation.Horizontal};foreach(var c in controls)r.Children.Add(c);return r;}
 static Border Block(UIElement c,string color=panel,double padding=0){
  return new Border{Child=c,Background=Color(color),Padding=Gap(padding),BorderBrush=Color(edge),BorderThickness=new Thickness(0,0,0,1)};
 }
 static T Docked<T>(DockPanel parent,T c,Dock dock=Dock.Top) where T:UIElement{DockPanel.SetDock(c,dock);parent.Children.Add(c);return c;}
 static void Cell(Grid g,UIElement c,int col,int row=0){Grid.SetColumn(c,col);Grid.SetRow(c,row);g.Children.Add(c);}
 static Grid Columns(params double[] sizes){var g=new Grid();foreach(double a in sizes)g.ColumnDefinitions.Add(new ColumnDefinition{Width=a<0?new GridLength(-a,GridUnitType.Star):new GridLength(a)});return g;}
 static ScrollViewer Scroll(UIElement c){return new ScrollViewer{Content=c,VerticalScrollBarVisibility=ScrollBarVisibility.Auto,HorizontalScrollBarVisibility=ScrollBarVisibility.Disabled};}
 static void MenuItem(ContextMenu m,string name,Action action){
  var b=new MenuItem{Header=name,Background=Color(panel),Foreground=Color(ink),Padding=new Thickness(6,4,24,4)};
  b.Click+=(s,e)=>action();m.Items.Add(b);
 }
 static ContextMenu Menu(){return new ContextMenu{Background=Color(panel),BorderBrush=Color(edge),Foreground=Color(ink),MinWidth=185,Padding=Gap(3)};}
 static Button Drop(string name,ContextMenu menu){
  var b=Btn(name,()=>{});b.Click+=(s,e)=>{menu.PlacementTarget=b;menu.Placement=System.Windows.Controls.Primitives.PlacementMode.Bottom;menu.IsOpen=true;};return b;
 }
 static GridSplitter Divider(bool horizontal=false){return new GridSplitter{HorizontalAlignment=HorizontalAlignment.Stretch,VerticalAlignment=VerticalAlignment.Stretch,Background=Color(edge),ResizeBehavior=GridResizeBehavior.PreviousAndNext,ResizeDirection=horizontal?GridResizeDirection.Rows:GridResizeDirection.Columns};}
 TextBlock status;
 DockPanel root,viewport,bottom;
 Grid layout,work;
 FrameworkElement code;
 Forms.Panel surface;
 TextBox search;
 StackPanel hierarchy,inspector;
 ListBox console;

 Button playControl;
 Button[] spaces,modes,lower;
 int activeWorkspace,lowerTab;
 double scale=1;
 [STAThread] static void Main(string[] args){
  var app=new Application();
  if(args.Length==2&&args[0]=="--verify-project"){VerifyProject(app,args[1]);return;}
  app.DispatcherUnhandledException+=(s,e)=>{File.AppendAllText(StateDir+@"\studio-errors.log",e.Exception+"\n");MessageBox.Show(e.Exception.Message,"ARQ Editor");e.Handled=true;};
  var win=new Studio();
  var size=args.FirstOrDefault(x=>x.StartsWith("--size="));
  if(size!=null){var dims=size.Substring(7).Split('x');win.WindowStartupLocation=WindowStartupLocation.Manual;win.Top=win.Left=0;win.Width=int.Parse(dims[0]);win.Height=int.Parse(dims[1]);args=args.Where(x=>x!=size).ToArray();}
  win.Loaded+=(s,e)=>{if(args.Length==1)win.Open(Project.Load(args[0],Engine),false);};
  app.Run(win);
 }
 Studio(){
  System.Threading.Thread.CurrentThread.CurrentCulture=CultureInfo.InvariantCulture;
  Title="ARQ Editor";Background=Color(bg);Foreground=Color(ink);FontSize=13;FontFamily=new FontFamily("Segoe UI");
  Width=Math.Min(1620,SystemParameters.WorkArea.Width);Height=Math.Min(980,SystemParameters.WorkArea.Height);WindowStartupLocation=WindowStartupLocation.CenterScreen;MinWidth=1000;MinHeight=680;
  Resources.MergedDictionaries.Add((ResourceDictionary)System.Windows.Markup.XamlReader.Parse(
  @"<ResourceDictionary xmlns='http://schemas.microsoft.com/winfx/2006/xaml/presentation' xmlns:x='http://schemas.microsoft.com/winfx/2006/xaml'>
    <SolidColorBrush x:Key='{x:Static SystemColors.HighlightBrushKey}' Color='#395575'/>
    <SolidColorBrush x:Key='{x:Static SystemColors.InactiveSelectionHighlightBrushKey}' Color='#344559'/>
    <SolidColorBrush x:Key='{x:Static SystemColors.InactiveSelectionHighlightTextBrushKey}' Color='#DCE7F4'/>
    <Style TargetType='TreeViewItem'>
      <Setter Property='Foreground' Value='#CDCED2'/>
      <Setter Property='FocusVisualStyle' Value='{x:Null}'/>
      <Setter Property='HorizontalContentAlignment' Value='Stretch'/>
      <Setter Property='Template'>
        <Setter.Value>
          <ControlTemplate TargetType='TreeViewItem'>
            <StackPanel>
              <Border x:Name='row' Background='Transparent' CornerRadius='3' MinHeight='26'>
                <DockPanel>
                  <ToggleButton x:Name='Expander' Width='18' Focusable='False' ClickMode='Press'
                     IsChecked='{Binding IsExpanded, RelativeSource={RelativeSource TemplatedParent}, Mode=TwoWay}'>
                    <ToggleButton.Template>
                      <ControlTemplate TargetType='ToggleButton'>
                        <Border Background='Transparent'>
                          <Path x:Name='chevron' Data='M 0 0 L 4 4 L 0 8' Stroke='#A8B1C0' StrokeThickness='1.5'
                             RenderTransformOrigin='0.5,0.5' HorizontalAlignment='Center' VerticalAlignment='Center'/>
                        </Border>
                        <ControlTemplate.Triggers>
                          <Trigger Property='IsChecked' Value='True'>
                            <Setter TargetName='chevron' Property='RenderTransform'><Setter.Value><RotateTransform Angle='90'/></Setter.Value></Setter>
                          </Trigger>
                          <Trigger Property='IsMouseOver' Value='True'><Setter TargetName='chevron' Property='Stroke' Value='#70BAFA'/></Trigger>
                        </ControlTemplate.Triggers>
                      </ControlTemplate>
                    </ToggleButton.Template>
                  </ToggleButton>
                  <ContentPresenter x:Name='PART_Header' ContentSource='Header' VerticalAlignment='Center' Margin='{TemplateBinding Padding}'/>
                </DockPanel>
              </Border>
              <ItemsPresenter x:Name='ItemsHost' Margin='16,0,0,0'/>
            </StackPanel>
            <ControlTemplate.Triggers>
              <Trigger Property='HasItems' Value='False'><Setter TargetName='Expander' Property='Visibility' Value='Hidden'/></Trigger>
              <Trigger Property='IsExpanded' Value='False'><Setter TargetName='ItemsHost' Property='Visibility' Value='Collapsed'/></Trigger>
              <Trigger SourceName='row' Property='IsMouseOver' Value='True'><Setter TargetName='row' Property='Background' Value='#303D4C'/></Trigger>
              <Trigger Property='IsSelected' Value='True'><Setter TargetName='row' Property='Background' Value='#395575'/></Trigger>
              <MultiTrigger>
                <MultiTrigger.Conditions>
                  <Condition Property='IsSelected' Value='True'/>
                  <Condition Property='IsSelectionActive' Value='False'/>
                </MultiTrigger.Conditions>
                <Setter TargetName='row' Property='Background' Value='#344559'/>
              </MultiTrigger>
            </ControlTemplate.Triggers>
          </ControlTemplate>
        </Setter.Value>
      </Setter>
    </Style>
    <Style TargetType='Button'><Setter Property='Template'><Setter.Value><ControlTemplate TargetType='Button'>
    <Border x:Name='surface' CornerRadius='3' Background='{TemplateBinding Background}' Padding='{TemplateBinding Padding}'><ContentPresenter VerticalAlignment='Center' HorizontalAlignment='{TemplateBinding HorizontalContentAlignment}'/></Border>
    <ControlTemplate.Triggers><Trigger Property='IsMouseOver' Value='True'><Setter TargetName='surface' Property='Background' Value='#363F4C'/></Trigger>
    <Trigger Property='IsPressed' Value='True'><Setter TargetName='surface' Property='Background' Value='#505560'/></Trigger></ControlTemplate.Triggers></ControlTemplate></Setter.Value></Setter></Style>
    </ResourceDictionary>"));
  // ScrollViewer creates its bars inside a template, beyond the window's implicit style scope.
  Application.Current.Resources.MergedDictionaries.Add((ResourceDictionary)System.Windows.Markup.XamlReader.Parse(
  @"<ResourceDictionary xmlns='http://schemas.microsoft.com/winfx/2006/xaml/presentation' xmlns:x='http://schemas.microsoft.com/winfx/2006/xaml'>
    <Style x:Key='ScrollPage' TargetType='RepeatButton'>
      <Setter Property='Focusable' Value='False'/>
      <Setter Property='Template'>
        <Setter.Value><ControlTemplate TargetType='RepeatButton'><Border Background='Transparent'/></ControlTemplate></Setter.Value>
      </Setter>
    </Style>
    <Style x:Key='ScrollGrip' TargetType='Thumb'>
      <Setter Property='Template'>
        <Setter.Value>
          <ControlTemplate TargetType='Thumb'>
            <Border Background='Transparent' Padding='2'>
              <Border x:Name='grip' CornerRadius='3' Background='#596777'/>
            </Border>
            <ControlTemplate.Triggers>
              <Trigger Property='IsMouseOver' Value='True'>
                <Setter TargetName='grip' Property='Background' Value='#8395AA'/>
              </Trigger>
              <Trigger Property='IsDragging' Value='True'>
                <Setter TargetName='grip' Property='Background' Value='#70BAFA'/>
              </Trigger>
            </ControlTemplate.Triggers>
          </ControlTemplate>
        </Setter.Value>
      </Setter>
    </Style>
    <Style TargetType='ScrollBar'>
      <Setter Property='OverridesDefaultStyle' Value='True'/>
      <Setter Property='Focusable' Value='False'/>
      <Setter Property='Background' Value='#1D2229'/>
      <Setter Property='Width' Value='11'/>
      <Setter Property='Template'>
        <Setter.Value>
          <ControlTemplate TargetType='ScrollBar'>
            <Border Background='{TemplateBinding Background}'>
              <Track x:Name='PART_Track' Orientation='Vertical' IsDirectionReversed='True'>
                <Track.DecreaseRepeatButton>
                  <RepeatButton Style='{StaticResource ScrollPage}' Command='{x:Static ScrollBar.PageUpCommand}'/>
                </Track.DecreaseRepeatButton>
                <Track.Thumb><Thumb Style='{StaticResource ScrollGrip}'/></Track.Thumb>
                <Track.IncreaseRepeatButton>
                  <RepeatButton Style='{StaticResource ScrollPage}' Command='{x:Static ScrollBar.PageDownCommand}'/>
                </Track.IncreaseRepeatButton>
              </Track>
            </Border>
          </ControlTemplate>
        </Setter.Value>
      </Setter>
      <Style.Triggers>
        <Trigger Property='Orientation' Value='Horizontal'>
          <Setter Property='Width' Value='Auto'/>
          <Setter Property='Height' Value='11'/>
          <Setter Property='Template'>
            <Setter.Value>
              <ControlTemplate TargetType='ScrollBar'>
                <Border Background='{TemplateBinding Background}'>
                  <Track x:Name='PART_Track' Orientation='Horizontal' IsDirectionReversed='False'>
                    <Track.DecreaseRepeatButton>
                      <RepeatButton Style='{StaticResource ScrollPage}' Command='{x:Static ScrollBar.PageLeftCommand}'/>
                    </Track.DecreaseRepeatButton>
                    <Track.Thumb><Thumb Style='{StaticResource ScrollGrip}'/></Track.Thumb>
                    <Track.IncreaseRepeatButton>
                      <RepeatButton Style='{StaticResource ScrollPage}' Command='{x:Static ScrollBar.PageRightCommand}'/>
                    </Track.IncreaseRepeatButton>
                  </Track>
                </Border>
              </ControlTemplate>
            </Setter.Value>
          </Setter>
        </Trigger>
      </Style.Triggers>
    </Style>
    </ResourceDictionary>"));
  var f=StateDir+@"\scale.txt";double value;if(File.Exists(f)&&double.TryParse(File.ReadAllText(f),out value))scale=Math.Min(1.6,Math.Max(0.75,value));
  ReadLayout();PreviewKeyDown+=Keys;
  Closing+=(s,e)=>{if(!Leave())e.Cancel=true;else ShutdownProject();};
  var timer=new DispatcherTimer{Interval=TimeSpan.FromMilliseconds(33)};timer.Tick+=(s,e)=>{if(playing&&game==null)Cmd("tick");};timer.Start();
  Manager();
 }
 void Zoom(double n){scale=Math.Max(0.75,Math.Min(1.6,Math.Round(n,2)));root.LayoutTransform=new ScaleTransform(scale,scale);File.WriteAllText(StateDir+@"\scale.txt",scale.ToString(CultureInfo.InvariantCulture));}
 string Choose(){
  using(var dlg=new Forms.FolderBrowserDialog{Description="Choose a trusted ARQ project folder on C"}){
   return dlg.ShowDialog()==Forms.DialogResult.OK?dlg.SelectedPath:null;
  }
 }
 void Pick(){var dir=Choose();if(dir!=null)Open(Project.Load(dir,Engine),false);}
 void Create(){
  var dlg=new Microsoft.Win32.SaveFileDialog{Title="New project directory",FileName="NewTrail",AddExtension=false,OverwritePrompt=true};
  if(dlg.ShowDialog()==true)Open(Project.Create(dlg.FileName,Engine),false);
 }
 void Keys(object sender,KeyEventArgs e){
  if(doc==null)return;bool ctrl=Keyboard.Modifiers.HasFlag(ModifierKeys.Control);
  if(e.Key==Key.F6&&!sample){Workspace(2);e.Handled=true;return;}
  if(e.Key==Key.F7){Workspace(0);e.Handled=true;return;}
  if(e.Key==Key.F9&&!sample){MaterialTab();e.Handled=true;return;}
  if(activeWorkspace==3&&e.Key!=Key.F8&&e.Key!=Key.F5){if(bench!=null)bench.KeyPress(e);return;}
  if(e.Key==Key.F8){Stop();e.Handled=true;return;}
  if(ctrl&&e.Key==Key.O){PickScene(false);e.Handled=true;return;}
  if(ctrl&&e.Key==Key.S){if(activeWorkspace==2)SaveCode();else SaveScene();e.Handled=true;return;}
  if(e.Key==Key.F5){if(playing||Alive(job))Stop();else Run();e.Handled=true;return;}
  if(ctrl&&e.Key==Key.B){BuildUser("build");e.Handled=true;return;}
  if(activeWorkspace==2){CodeKey(e,ctrl);return;}
  if(Keyboard.FocusedElement is TextBox)return;
  if(ctrl&&e.Key==Key.N)PickScene(true);else if(ctrl&&e.Key==Key.Z)Cmd("undo");else if(ctrl&&e.Key==Key.Y)Cmd("redo");else if(ctrl&&e.Key==Key.D)Cmd("duplicate");
  else if(e.Key==Key.Delete)Cmd("delete");else if(e.Key==Key.F)Send(preview,"focus");else if(e.Key==Key.W)Tool(0);else if(e.Key==Key.E)Tool(1);else if(e.Key==Key.R)Tool(2);else return;e.Handled=true;
 }
 void UpdateTitle(){Title=(sample?"Alpine":project.Name)+"    —    ARQ Editor";DrawTabs();}
 void BuildUser(string action){if(project!=null&&SaveAll())Build(action,project,false,null);}
 void Tool(int n){tool=n;Send(preview,"tool\t"+n);Active(modes,n);}
 void Active(Button[] buttons,int n){for(int j=0;j<buttons.Length;j++){buttons[j].Foreground=Color(n==j?gold:muted);buttons[j].Background=Color(n==j?hot:panel);}}
 void Workspace(int n){
  if(n==2&&sample)return;bool material=n==3;activeWorkspace=n;Active(spaces,material?2:n==2?1:0);
  materialDeck.Visibility=material?Visibility.Visible:Visibility.Collapsed;
  materialDetails.Visibility=materialDeck.Visibility;sceneDetails.Visibility=material?Visibility.Collapsed:Visibility.Visible;
  if(material)StopPreview();else if(n==0&&header!=null&&preview==null&&!playing)StartPreview(header[5].StartsWith("1 "));
  viewport.Visibility=n!=0?Visibility.Collapsed:Visibility.Visible;code.Visibility=n==2?Visibility.Visible:Visibility.Collapsed;
  if(n==2)InitCode();else if(!material)RefreshDetails();
 }
}
