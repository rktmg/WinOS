// A small .NET Framework window. Its title says that managed code ran, and on how many bits.
using System;
using System.Linq;
using System.Windows.Forms;

class Program
{
    [STAThread]
    static void Main()
    {
        var sum = Enumerable.Range(1, 5).Select(i => i * i).Sum();
        Application.Run(new Form { Text = "dotnet ok " + (IntPtr.Size * 8) + " sum " + sum, Width = 420, Height = 220 });
    }
}
