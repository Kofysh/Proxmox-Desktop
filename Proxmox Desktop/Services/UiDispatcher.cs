using Microsoft.UI.Dispatching;

namespace ProxmoxDesktop.Services;

public sealed class UiDispatcher(DispatcherQueue queue) : IUiDispatcher
{
    public bool HasThreadAccess => queue.HasThreadAccess;
    public void Enqueue(Action action)
    {
        if (!queue.TryEnqueue(() => action())) throw new InvalidOperationException("The window dispatcher has shut down.");
    }
    public Task<T> InvokeAsync<T>(Func<T> action)
    {
        if (HasThreadAccess) return Task.FromResult(action());
        var completion = new TaskCompletionSource<T>(TaskCreationOptions.RunContinuationsAsynchronously);
        if (!queue.TryEnqueue(() =>
        {
            try { completion.SetResult(action()); }
            catch (Exception ex) { completion.SetException(ex); }
        })) completion.SetException(new InvalidOperationException("The window dispatcher has shut down."));
        return completion.Task;
    }
}
