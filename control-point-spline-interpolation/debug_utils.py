"""
Utility functions for debugging the airfoil application
"""

def print_array_info(arr, name="Array"):
    """Print detailed information about a numpy array for debugging"""
    if arr is None:
        print(f"{name}: None")
        return
        
    import numpy as np
    shape_str = f"Shape: {arr.shape}" if hasattr(arr, 'shape') else "No shape (scalar)"
    dtype_str = f"Type: {arr.dtype}" if hasattr(arr, 'dtype') else f"Type: {type(arr)}"
    
    try:
        if np.isscalar(arr):
            print(f"{name}: {arr} ({dtype_str})")
        elif len(arr) == 0:
            print(f"{name}: Empty array ({dtype_str}, {shape_str})")
        else:
            min_val = np.min(arr)
            max_val = np.max(arr)
            mean_val = np.mean(arr)
            has_nan = np.isnan(arr).any() if hasattr(arr, 'any') else False
            has_inf = np.isinf(arr).any() if hasattr(arr, 'any') else False
            
            print(f"{name}: {shape_str}, {dtype_str}")
            print(f"  Range: [{min_val}, {max_val}], Mean: {mean_val}")
            print(f"  Has NaN: {has_nan}, Has Inf: {has_inf}")
            
            # Print a sample of the array
            if len(arr) <= 10:
                print(f"  Values: {arr}")
            else:
                print(f"  First 5 values: {arr[:5]}")
                print(f"  Last 5 values: {arr[-5:]}")
    except Exception as e:
        print(f"{name}: Error analyzing array - {str(e)}")
