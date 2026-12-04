using System.Collections.ObjectModel;
using System.ComponentModel;
using System.Runtime.CompilerServices;

namespace Hearth.Desktop.Logic;

/// <summary>
/// A view model's base: change notification for XAML's bindings. Set on
/// the UI thread only: the view models await their blocking calls on
/// <see cref="Task.Run(Action)"/>, and the continuation comes back on the
/// UI thread's synchronisation context, where the bindings read.
/// </summary>
public abstract class Observable : INotifyPropertyChanged
{
    /// <inheritdoc/>
    public event PropertyChangedEventHandler? PropertyChanged;

    /// <summary>Sets <paramref name="field"/> and tells the bindings, when it changed.</summary>
    protected bool Set<T>(ref T field, T value, [CallerMemberName] string? name = null)
    {
        if (EqualityComparer<T>.Default.Equals(field, value))
        {
            return false;
        }
        field = value;
        Raise(name!);
        return true;
    }

    /// <summary>Tells the bindings that <paramref name="name"/> changed.</summary>
    protected void Raise(string name) => PropertyChanged?.Invoke(this, new PropertyChangedEventArgs(name));
}

/// <summary>Keeps a bound list equal to a new one without replacing it.</summary>
public static class Lists
{
    /// <summary>
    /// Makes <paramref name="list"/> hold <paramref name="fresh"/>'s items in
    /// its order: items with a key already shown are kept (and updated by
    /// <paramref name="update"/>), so a row being hovered or a progress bar
    /// moving is not redrawn from nothing on every refresh.
    /// </summary>
    public static void Sync<T>(ObservableCollection<T> list, IReadOnlyList<T> fresh, Func<T, string> key, Action<T, T> update)
    {
        for (var i = 0; i < fresh.Count; i++)
        {
            var k = key(fresh[i]);
            var at = -1;
            for (var j = i; j < list.Count; j++)
            {
                if (key(list[j]) == k)
                {
                    at = j;
                    break;
                }
            }
            if (at < 0)
            {
                list.Insert(i, fresh[i]);
                continue;
            }
            if (at != i)
            {
                list.Move(at, i);
            }
            update(list[i], fresh[i]);
        }
        while (list.Count > fresh.Count)
        {
            list.RemoveAt(list.Count - 1);
        }
    }
}
