namespace ProxmoxDesktop.Services;

public interface IUiDispatcher
{
    bool HasThreadAccess { get; }
    void Enqueue(Action action);
    Task<T> InvokeAsync<T>(Func<T> action);
}
