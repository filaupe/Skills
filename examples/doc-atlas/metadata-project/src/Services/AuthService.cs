// Synthetic fixture illustrating the documented boolean contract.
public static class AuthService
{
    public static bool IsValid(string identity, bool sessionValid) =>
        !string.IsNullOrEmpty(identity) && sessionValid;
}
